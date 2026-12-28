//! The OS Store's pages (companion/mac/taste/os-store, version 8 and 656 of version 22): the store with what is new, the categories and
//! whole systems, and Time Machine as one black key at its foot; one page for a change and for a system, a phone in its middle, which says
//! whether it is on the phone and takes it off; what you made, on its way into the store. There is no place for what is installed (the owner,
//! 27 December: "I don't particularly like the Installed section"): all of it stands in one list behind Time Machine. Each page is laid out in points from the top of what scrolls and drawn from that; a touch is looked
//! up in the same layout.
use crate::data::{self, Index, Installed, Item, Ref, CATEGORIES, NEW, SYSTEMS};
use crate::edit::{self, Edit, Sheet};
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
        head::Head,
        arrival::{self, Arrival, Goal},
        page::{self, Card, Pen},
        parts::{self as p, Says, INK, SOFT, TW, TX, W, X},
        pics::{self, Picture},
        stars::Stars,
        worn::{Form, Tried},
    },
    Canvas, Fonts, Rect,
};

/// What a touch can press. A change by its place in the store's list, what was made by its place in that list.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    Back,
    Plus,
    Cols,
    Search,
    Clear,
    Item(u16),
    Cat(u8),
    /// The page's one key.
    Do,
    /// The other way to do it, when two changes do not fit.
    Instead,
    /// Beside it, of what comes with the phone: it is there until the phone is locked; or, while it is tried, it goes again.
    Try,
    Remove(u16),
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
    /// A category, all whole systems (5) or all that is new (6).
    Cat(u8),
    Item(u16),
    Full,
    Search,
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

/// What only this store draws: Time Machine's key, a line of the leaderboard (its place, whether it is the owner's), a person's face, large,
/// and the parts of the page that edits yours (edit.rs `draw`).
pub enum Own {
    Machine,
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
}

pub type El = page::El<Hit, Own>;
pub type Trail = page::Trail<Hit>;
pub type Page = page::Page<Hit, Own>;

pub struct Over {
    pub scr: Scr,
    pub scroll: Scroller,
    head: Head,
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
    Cols,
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
    /// How far the first page is up, and so much of its head is (shop/head.rs); and the pages over it.
    pub front: Scroller,
    head: Head,
    /// So far the page in front scrolls (`fit`).
    most: f32,
    pub stack: Vec<Over>,
    pub pressed: Option<Hit>,
    /// The rows a finger is on or has just left; the keys, which give in under it; the keys that fetch something, by what they are about,
    /// each with how its picture is seen (shop/arrival.rs), and whether one has gone through its words where nobody saw it.
    pub fading: fp::parts::Fading<Hit>,
    pub press: Touch<Hit>,
    arrivals: HashMap<String, Arrival>,
    rehearsed: bool,
    /// So many parts of Time Machine have been drawn where nobody saw it.
    timed: usize,
    /// The touch that came last did nothing but press one of them.
    pub quiet: bool,
    down: Option<Down>,
    pub index: Index,
    pub loading: bool,
    pub error: String,
    pub installed: Installed,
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
    pub three: bool,
    pub typed: String,
    /// The search's.
    pub keyboard: Keyboard,
    /// The caret of what is typed, and what is taken of it.
    pub field: Field,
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
const TIME: &str = "time";

/// What the second key on the page of `repo` is about.
fn beside(repo: &str) -> String {
    format!("{repo} beside")
}

/// What stands under the key of what the phone came with, when it is on.
const CAME: &str = "It came with Violet";
/// What a key says while the phone's own question is up.
pub const ALLOW: &str = "Allow it on your phone";
/// Whether that is the store's first page, with Time Machine's key at its foot.
fn leads_to_time(page: &Page) -> bool {
    matches!(page.foot, Some((El::Own(Own::Machine), _)))
}
/// The key about `about` as it is to be: on Time Machine's black page it is white.
fn first(about: &str, goal: &Goal) -> Arrival {
    let arrival = Arrival::new(goal);
    if about == TIME { arrival.night() } else { arrival }
}

/// So many phones are on the first page under New.
const FIRST: usize = 4;
/// Where the search stands, 8 under the round keys and 8 from the glass, and how high it is; what scrolls begins 20 under it. All of that head goes away with the page, and is back as soon as one scrolls up (the owner,
/// 28 December: "dont like that being sticky, it should just reappear when scrolling up"; in the App Store it stands).
const FIELD: f32 = p::DISC_Y + 44.0 + 8.0;
const FIELD_H: f32 = st::FIELD_H;
/// Where the screen of the phone on a change's page begins; how two keys turn into one.
const PHONE: f32 = p::BELOW + 4.0;
/// The phone of what comes with this one begins so much lower: the message that says that it is on now is 106 deep and as black as the phone's own frame, and there is white between them.
const LOWER: f32 = 12.0;
/// So many phones are kept ready for Time Machine: two that went by, those one sees, and as many more as a finger throws by.
const NEAR: usize = 12;
/// Its key at the foot of the store: what it says, how large its sign is, and from where to where across that one sees something of it.
const MACHINE: &str = "Time Machine";
const PAST: f32 = 28.0;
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
            front: Scroller::new(800.0, 0.0),
            head: Head::default(),
            most: 0.0,
            stack: Vec::new(),
            pressed: None,
            fading: Default::default(),
            press: Touch::default(),
            arrivals: HashMap::new(),
            rehearsed: false,
            timed: 0,
            quiet: false,
            down: None,
            loading: index.items.is_empty(),
            index,
            error: String::new(),
            installed,
            pics: HashMap::new(),
            job: Job::default(),
            making: RefCell::default(),
            mine: Vec::new(),
            ships: Vec::new(),
            tried: None,
            leaves: None,
            lead: None,
            paired: false,
            three: false,
            typed: String::new(),
            keyboard: Keyboard::with_action("search").without_emoji().leading(),
            field: Default::default(),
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
            None => &mut self.front,
        }
    }
    pub fn list_ref(&self) -> &Scroller {
        match self.stack.last() {
            Some(o) => &o.scroll,
            None => &self.front,
        }
    }
    /// How high the head of a page is that goes away with what scrolls and comes back. (One that is written on keeps its keys, and the search its field.)
    fn head_of(scr: Scr) -> Option<f32> {
        match scr {
            Scr::Main => Some(FIELD + FIELD_H),
            Scr::Had | Scr::Board | Scr::Cat(_) => Some(page::HEAD),
            Scr::Page => Some(page::HEAD_2),
            _ => None,
        }
    }
    /// A page whose head goes, as that stands now.
    fn goes(&self, scr: Scr, back: bool) -> Page {
        let head = if scr == Scr::Main { &self.head } else { self.stack.iter().rev().find(|o| o.scr == scr).map_or(&self.head, |o| &o.head) };
        Page { fixed: App::head_of(scr).unwrap_or(0.0), goes: Some(head.up()), ..Page::new(800.0, back) }
    }
    /// So much of the head of a page is out of sight.
    pub fn up(&self) -> f32 {
        self.stack.last().map_or(&self.head, |o| &o.head).up()
    }
    /// One frame of the head of the page in front, after its list's own. True: it, or the page with it, stands elsewhere.
    pub fn heads(&mut self, now: Instant) -> bool {
        let Some(high) = App::head_of(self.scr()) else { return false };
        let rests = self.down.is_none() && !self.list_ref().moving() && !self.list_ref().tracking();
        let (most, still) = (self.most, self.still);
        let (head, list) = self.stack.last_mut().map_or((&mut self.head, &mut self.front), |o| (&mut o.head, &mut o.scroll));
        head.follow(list, most, high, rests, still, now)
    }
    pub fn heads_move(&self) -> bool {
        self.stack.last().map_or(&self.head, |o| &o.head).moving()
    }

    pub fn item(&self, i: u16) -> Option<&Item> {
        self.index.items.get(i as usize)
    }
    fn number(&self, item: &Item) -> u16 {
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
    fn on(&self, item: &Item) -> bool {
        if ships::came(&item.repo) { !self.installed.own().any(|c| c.part == item.part) } else { self.installed.has(&item.repo) }
    }
    /// Whether it is only tried.
    fn trying(&self, item: &Item) -> bool {
        self.tried.as_ref().is_some_and(|t| ships::form(&item.repo) == Some(t.form))
    }
    /// The picture of Home as it looks now: of the newest thing on the phone that changes how it looks, or as it came.
    fn home_now(&self) -> String {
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
                self.front.set(0.0);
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
    }

    // ------------------------------------------------------------ the pages

    pub fn page(&self, f: &Typography, scr: Scr) -> Page {
        match scr {
            Scr::Main => self.store(f),
            Scr::Had => self.had(f),
            Scr::Board => self.board(),
            Scr::Cat(k) => self.category(f, k),
            Scr::Item(i) => self.about(f, i),
            Scr::Full => Page { full: true, ..Page::new(800.0, false) },
            Scr::Search => self.search(),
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

    fn phones(&self, page: &mut Page, f: &Typography, items: &[&Item], three: bool) {
        let card = |item: &&Item| {
            let second = if self.on(item) { "On your phone".into() } else if item.checked { format!("@{}", item.by) } else { "Being checked".into() };
            let [first, second] = if three { page::small(f, &item.name, &second) } else { [item.name.clone(), second] };
            Card { pic: item.picture.clone(), sign: String::new(), first, second, hit: Some(Hit::Item(self.number(item))) }
        };
        page.phones(items.iter().map(card).collect(), three);
    }

    /// What this phone may see of the store, the newest first: checked, or its owner's own.
    fn newest(&self) -> Vec<&Item> {
        self.index.newest().into_iter().filter(|i| i.checked || i.by.eq_ignore_ascii_case(&self.me)).collect()
    }

    #[cfg(test)]
    pub fn newest_for_test(&self) -> String {
        self.newest()[1].name.clone()
    }

    fn store(&self, f: &Typography) -> Page {
        let mut page = Page { foot: Some((El::Own(Own::Machine), Some(Hit::Time))), ..self.goes(Scr::Main, false) };
        page.at(X, p::DISC_Y, 44.0, 44.0, El::Disc("ranks"), Some(Hit::Board));
        page.at(304.0, p::DISC_Y, 44.0, 44.0, El::Disc("plus"), Some(Hit::Plus));
        page.at(X, p::NAME_Y, W, 22.0, El::Title("OS Store".into()), None);
        page.at(TX, FIELD, TW, FIELD_H, El::Search(None), Some(Hit::Search));
        page.height = FIELD + FIELD_H;
        self.news(&mut page, f);
        let new = self.newest();
        if new.is_empty() {
            page.middle(f, 64.0, if self.loading { "The store is on its way" } else if self.error.is_empty() { "Nothing is in the store yet" } else { &self.error });
            if !self.loading {
                page.key(24.0, "Try again", "turn", false, Some(Hit::Retry));
            }
            page.height += 28.0;
        } else {
            // (whole phones, two in a row: one sees at once what each of them changes. As names they were a page of grey boxes, and the owner, 26
            // December: "so the OS Store is not as empty")
            page.part(20.0, NEW, (new.len() > FIRST).then_some(Hit::Cat(6)));
            self.phones(&mut page, f, &new[..new.len().min(FIRST)], false);
            // (only what comes with the phone, or was made on the Mac: the store's own list is not there)
            if !self.index.items.iter().any(Item::public) {
                if self.loading {
                    page.say(16.0, "Loading more");
                } else if !self.error.is_empty() {
                    page.text(f, 16.0, &self.error);
                    page.key(16.0, "Try again", "turn", false, Some(Hit::Retry));
                }
            }
        }
        page.part(28.0, "Categories", None);
        let top = page.height;
        for (n, (name, sign)) in CATEGORIES.iter().enumerate() {
            let half = (p::TW - p::GAP) / 2.0;
            let (x, y, w) = if n == 0 { (TX, top, p::TW) } else { (TX + (half + p::GAP) * ((n - 1) % 2) as f32, top + (132.0 + p::GAP) * (1 + (n - 1) / 2) as f32, half) };
            page.at(x, y, w, 132.0, El::Tile(name, sign), Some(Hit::Cat(n as u8)));
        }
        page.height = top + (132.0 + p::GAP) * 3.0 - p::GAP;
        let systems: Vec<&Item> = self.index.of(SYSTEMS).into_iter().filter(|i| i.checked).collect();
        if !systems.is_empty() {
            page.part(28.0, SYSTEMS, (systems.len() > 2).then_some(Hit::Cat(5)));
            self.phones(&mut page, f, &systems[..systems.len().min(2)], false);
        }
        // (the last of it comes to stand clear of the key at the foot)
        page.height += 800.0 - page::FOOT_KEY + 24.0;
        page
    }

    /// What is said before anything else in the store, and mostly there is nothing: what a new Violet came without, what the Mac works on, that one restart is
    /// missing, and what there is a newer one of.
    fn news(&self, page: &mut Page, f: &Typography) {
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

    fn category(&self, f: &Typography, k: u8) -> Page {
        let name = CATEGORIES.get(k as usize).map_or(if k == 6 { NEW } else { SYSTEMS }, |c| c.0);
        let items: Vec<&Item> = if k == 6 { self.newest() } else { self.index.of(name).into_iter().filter(|i| i.checked || i.by.eq_ignore_ascii_case(&self.me)).collect() };
        let mut page = self.goes(Scr::Cat(k), true);
        page.head(name, "");
        if items.is_empty() {
            page.say(60.0, "Nothing here yet. Be the first.");
            page.violet(28.0, "Make one with Violet", Hit::Make);
        } else if k == 0 || k == 5 {
            page.right = Some((if self.three { "two" } else { "three" }, Hit::Cols));
            self.phones(&mut page, f, &items, self.three);
        } else {
            self.rows(&mut page, &items);
        }
        page.height += 40.0;
        page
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
            return if self.on(item) { off("On your phone", "check") } else { key("Install", "get") };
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
        (Goal::Quiet(Says::word(self.second(item))), self.own_of(item).filter(|_| !self.trying(item)).map_or(Hit::Try, Hit::Remove))
    }
    fn second(&self, item: &Item) -> &'static str {
        match self.own_of(item) {
            _ if self.trying(item) => "Go back",
            Some(_) => "Remove",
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
                page.say(SAYS, &was.unwrap_or_else(|| self.under(item)));
            }
            return;
        } else if let Some(n) = self.own_of(item).filter(|_| !self.job.going() && !matches!(self.job.state, State::Restart | State::Leaving)) {
            page.key(p::GAP, "Remove", "", false, Some(Hit::Remove(n)));
        }
        page.say(SAYS, &self.under(item));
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
    }
    /// One frame of them and of the keys under a finger. True while something of it moves.
    pub fn flow(&mut self, now: Instant) -> bool {
        self.frame = now;
        // (a light runs through the row of what the Mac works on, on a page that has rows)
        let mut moves = !self.still && self.job.going() && matches!(self.scr(), Scr::Main | Scr::Had | Scr::Cat(_) | Scr::Item(_) | Scr::Search);
        for (about, goal) in self.goals(self.scr()) {
            let new = first(&about, &goal);
            let arrival = self.arrivals.entry(about).or_insert(new);
            moves |= arrival.go(&goal, now, self.still);
            if arrival.arrived() {
                fp::feel::haptic("success");
            }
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
    /// where nobody sees it (on `cv`), and what its picture is out of focus with is made, a small part a turn, as long as nothing moves.
    pub fn rehearse(&mut self, cv: &mut Canvas, f: &Typography) {
        let page = self.scr();
        let pics: Vec<String> = match page {
            Scr::Time => self.time.moments().get(self.time.chosen()).map(|m| self.picture_of(m)).into_iter().collect(),
            _ => self.pictures(page),
        };
        if matches!(page, Scr::Main | Scr::Time) && self.time.write(f, self) {
            return;
        }
        if page == Scr::Main && self.timed < Time::PARTS {
            self.time.rehearse(cv, f, self.timed);
            self.timed += 1;
            return;
        }
        let Some((_, Goal::Key(says) | Goal::Back(says))) = self.goals(page).pop().filter(|_| !self.still && !self.job.going()) else { return };
        let more = pics.get(self.turn.target.max(0.0) as usize).and_then(|p| self.pics.get(p)).is_some_and(Picture::soften);
        if !more && !std::mem::replace(&mut self.rehearsed, true) {
            arrival::rehearse(cv, f, [88.0, 604.0, 264.0], &says, &Says::word("Installing"));
        }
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
        let mut page = self.goes(Scr::Had, true);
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
        let mut page = self.goes(Scr::Board, true);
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

    fn search(&self) -> Page {
        let mut page = Page { fixed: p::FIELD_Y + FIELD_H, ..Page::new(800.0 - violet::keyboard::HEIGHT, false) };
        page.at(TX, p::FIELD_Y, TW, FIELD_H, El::Search(Some(self.typed.clone())), Some(Hit::Clear));
        page.height = p::FIELD_Y + FIELD_H;
        if self.typed.trim().is_empty() {
            let w = (p::TW - 3.0 * p::GAP) / 4.0;
            for (n, (name, sign)) in [("Systems", "system"), CATEGORIES[0], CATEGORIES[1], CATEGORIES[2]].into_iter().enumerate() {
                page.at(TX + (w + p::GAP) * n as f32, page.height + 8.0, w, 88.0, El::Tile(name, sign), Some(Hit::Cat(if n == 0 { 5 } else { n as u8 - 1 })));
            }
            page.height += 96.0;
            return page;
        }
        let hits: Vec<&Item> = self.index.search(&self.typed).into_iter().filter(|i| i.checked).take(8).collect();
        page.height += 8.0;
        self.rows(&mut page, &hits);
        if hits.is_empty() {
            page.at(X, 204.0, W, 20.0, El::Centre(format!("Nobody has made “{}” yet.", self.typed.trim()), SOFT), None);
            page.height = page.view - st::KEY_H - 12.0;
            page.violet(0.0, "Make it with Violet", Hit::Make);
            page.height = page.view;
        }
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
        let mut page = self.goes(Scr::Page, true);
        if self.job.page.is_none() {
            return page;
        }
        page.head(&self.sheet.name, &self.sheet.line);
        page.turning(&self.pictures(Scr::Page), self.turn.value, Some(Hit::Full));
        if !self.sheet.text.is_empty() {
            page.text(f, if self.sheet.shots.len() > 1 { 24.0 } else { 14.0 }, &self.sheet.text);
        }
        let (goal, on) = self.goal_yours();
        if on {
            page.word = Some(page::Word { text: "Edit", dark: false, off: self.keeping.is_some(), hit: Hit::Edit });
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
        if self.still { 0.0 } else { self.since.elapsed().as_secs_f64() }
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
    /// The page under the one in front, how far down it is, and how much of its head is away.
    pub fn below(&self) -> Option<(Scr, f32, f32)> {
        let n = self.stack.len();
        match n {
            0 => None,
            1 => Some((Scr::Main, self.front.shown(), self.head.up())),
            _ => Some((self.stack[n - 2].scr, self.stack[n - 2].scroll.shown(), self.stack[n - 2].head.up())),
        }
    }
    pub fn draw_under(&self, cv: &mut Canvas, f: &Typography, fonts: &Fonts) {
        if let Some((scr, off, _)) = self.below() {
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
    /// The field of the search, on its page.
    pub fn on_field(&self, y: f32) -> bool {
        (p::FIELD_Y..p::FIELD_Y + FIELD_H).contains(&y)
    }

    /// The pen a page is drawn with, handed to `then`.
    fn with_pen<R>(&self, f: &Typography, front: bool, then: impl FnOnce(&Pen<Hit, Own>) -> R) -> R {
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
            ask: "Search the OS Store",
            face: &|cv: &mut Canvas, name: &str, x, y| self.faces.draw(cv, name, x, y),
            own: &|cv: &mut Canvas, what: &Own, at: [f32; 4], down, pressed| self.own(cv, f, what, at, (down, pressed), t),
            moves: &|what| matches!(what, Own::More(true)),
        })
    }

    /// The field one writes in, what stands in it, and its keyboard.
    pub fn written(&self) -> Option<(&Field, &str, &Keyboard)> {
        match self.scr() {
            Scr::Search => Some((&self.field, &self.typed, &self.keyboard)),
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
        let page = self.page(f, scr);
        if page.full {
            self.draw_full(cv, pressed(Hit::Back));
            return;
        }
        self.paint(cv, f, &page, off, front);
        match scr {
            Scr::Search => self.keyboard.draw_grey(cv, fonts),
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
        if !matches!(scr, Scr::Search) {
            fp::home_indicator(cv);
        }
    }

    /// What moves on the page by itself (its signs, the ring in a key, the caret), drawn again and nothing else; where that was.
    pub fn breathe(&self, cv: &mut Canvas, f: &Typography) -> Rect {
        let scr = self.scr();
        let mut all = Rect::new(0, 0, 0, 0);
        if matches!(scr, Scr::Time | Scr::Full) {
            return all;
        }
        let (page, off) = (self.page(f, scr), self.list_ref().shown());
        // (nothing under the keyboard)
        let view = st::rect(0.0, 0.0, 360.0, page.view + if page.view < 800.0 { -st::FOOT_EDGE } else { 0.0 });
        // (the sign in the key at the foot draws itself, as those of the page do)
        let key = leads_to_time(&page) && !self.still && self.t() < p::RESTS;
        let [x, y] = Self::machine_sign(f, [X, page::FOOT_KEY, W]);
        self.with_pen(f, true, |pen| {
            let field = self.written().map_or(Vec::new(), |(field, text, _)| field.lives(text));
            let key = key.then(|| st::rect(x - 3.0, y - 3.0, PAST + 6.0, PAST + 6.0));
            if page.half_gone() {
                self.paint(cv, f, &page, off, true);
                all = cv.bounds();
                return;
            }
            for part in pen.lively(&page, off).into_iter().chain(field).chain(key).map(|r| r.intersect(view)).filter(|r| !r.is_empty()) {
                cv.set_clip(part);
                self.paint(cv, f, &page, off, true);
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
    /// page, a question is up.
    pub fn rooms(&self, f: &Typography) -> Option<Vec<Rect>> {
        let scr = self.scr();
        if scr == Scr::Time {
            return self.time.rooms(&self.press, self.arrivals.get(TIME));
        }
        if scr == Scr::Edit && self.edit.ask.value > 0.001 {
            return None;
        }
        let page = self.page(f, scr);
        if page.half_gone() {
            return None;
        }
        let off = self.list_ref().shown();
        let mut out = self.with_pen(f, true, |pen| pen.touched(&page, off, Hit::Back));
        if let Some((seam, [x, y])) = self.seam() {
            out.extend(seam.rooms(x, y));
        }
        for q in &page.put {
            match &q.el {
                // (all that is under it closes up)
                El::Own(Own::Turns(..)) => out.push(st::rect(0.0, q.y - off - 12.0, 360.0, 800.0)),
                El::Own(Own::Both(i)) if self.both_move(*i) => out.push(page::room([q.x, q.y - off, q.w, q.h])),
                _ => {}
            }
        }
        out.extend(self.written().and_then(|(field, text, _)| field.covers(text)));
        Some(out)
    }

    fn own(&self, cv: &mut Canvas, f: &Typography, what: &Own, [x, y, w, h]: [f32; 4], (down, pressed): (f32, Pressed), t: f64) {
        match what {
            Own::Machine => self.machine(cv, f, [x, y, w], pressed, t),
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
            yours => edit::draw(cv, f, yours, [x, y, w, h], down, pressed, t),
        }
    }

    /// The key that leads to Time Machine (841 of the canvas): black, and white on a black page, as every key there that matters. Its sign is a clock that is turned back, drawn with the marker. (The owner, 27
    /// December, of the three small phones that stood in it: "I don't want the icon for the Time Machine to be the phone … I want that to be in our Tell-Violet scribble, rough sketched marker".)
    fn machine(&self, cv: &mut Canvas, f: &Typography, at: [f32; 3], pressed: Pressed, t: f64) {
        let look = p::Look::DARK;
        p::key_ground(cv, at, st::FOOT_CORNER, look, pressed);
        let [left, top] = Self::machine_sign(f, at);
        p::sign(cv, "time", left, top, PAST, t, self.still, look.ink);
        f.label(cv, p::key_style(), MACHINE, left + PAST_INK[1] + 12.0, at[1] + (st::KEY_H - p::key_style().line) / 2.0, look.ink);
    }
    /// Where that sign stands in the key: what one sees of it and the word, 12 after it, are together in the middle.
    fn machine_sign(f: &Typography, [x, y, w]: [f32; 3]) -> [f32; 2] {
        let both = PAST_INK[1] - PAST_INK[0] + 12.0 + f.width(p::key_style(), MACHINE);
        [(x + (w - both) / 2.0 - PAST_INK[0]).round(), y + (st::KEY_H - PAST) / 2.0]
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
        // the words of the search or of the field that is open, and what is taken of them
        if self.scr() == Scr::Search && self.field.touch(&mut self.typed, kind, x, y).is_some() || self.scr() == Scr::Edit && self.edit.touch(kind, x, y) {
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
            Hit::Cols => Ask::Cols,
            Hit::Search => {
                self.typed.clear();
                self.keyboard = Keyboard::with_action("search").without_emoji().leading();
                self.field.clear();
                Ask::Open(Scr::Search)
            }
            Hit::Clear => {
                if self.typed.is_empty() {
                    return Some(Ask::Close);
                }
                self.typed.clear();
                return None;
            }
            Hit::Item(i) => Ask::Open(Scr::Item(i)),
            Hit::Cat(k) => Ask::Open(Scr::Cat(k)),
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
            Hit::Time => {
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
            Hit::Make => Ask::Make(if page == Scr::Search { self.typed.trim().to_string() } else { String::new() }),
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
        self.stack.push(Over { scr, scroll: Scroller::new(800.0, 0.0), head: Head::default(), leaf });
        self.since = Instant::now();
        self.stands(scr);
        self.fit(f);
    }

    /// The lists know how far they scroll (after something on the page changed).
    pub fn fit(&mut self, f: &Typography) {
        let page = self.page(f, self.scr());
        let (view, max) = (page.view, page.max());
        self.most = max;
        // (the keyboard goes, and the page stood further up than it can without it: it comes down with it)
        let (at, held) = (self.list_ref().offset(), self.list_ref().moving() || self.list_ref().tracking());
        if self.scr() == Scr::Edit && self.edit.goes_down() && at > max {
            if !self.edit.room.goes() && !held {
                self.edit.rides(at, max);
            }
            return self.list().resize(view, at);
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
mod tests {
    use super::*;

    #[test]
    fn what_is_only_on_the_mac_stands_in_the_store_for_its_maker_until_it_is_there() {
        let mut app = App::new(Index::default(), Installed::default());
        app.me = "Ann".into();
        let m = |id: &str, here: &str, repo: &str| Mine { id: id.into(), name: id.into(), line: "x".into(), category: "Fun".into(), here: here.into(), repo: repo.into(), ..Mine::default() };
        let commit = "c".repeat(40);
        app.made(vec![m("snow", &commit, ""), m("rain", "", ""), m("night", &commit, "Ann/violet-night")]);
        let shown = |a: &App| a.index.items.iter().map(|i| i.repo.clone()).collect::<Vec<_>>();
        assert_eq!(shown(&app), ["made/snow", "made/night"], "what was never built is not there; what is in the store and not in its list yet is");
        assert!(app.loading, "the list itself is still on its way");
        // its page stays open while the store's list comes in, and the store's own takes the place of the Mac's
        app.stack.push(Over { scr: Scr::Item(0), scroll: Scroller::new(800.0, 0.0), head: Head::default(), leaf: None });
        let there = Item { repo: "Ann/violet-night".into(), commit, name: "night".into(), checked: true, ..Item::default() };
        app.learn(Index { items: vec![there], github: true });
        assert_eq!(shown(&app), ["Ann/violet-night", "made/snow"]);
        assert_eq!((app.scr(), app.loading), (Scr::Item(1), false));
    }

    /// Your page as the Mac sent it, open.
    fn yours() -> App {
        let mut app = App::new(Index::default(), Installed::default());
        app.paired = true;
        app.still = true;
        let shot = |n: &str| crate::job::Shot { name: n.into(), at: format!("/tmp/{n}") };
        let page = Mine { id: "snow".into(), name: "Snow".into(), line: "It snows".into(), text: "Slowly.".into(), category: "Fun".into(), shots: vec![shot("phone.png")], ..Mine::default() };
        app.heard(Job { state: State::Page, how: "publish".into(), about: "snow".into(), page: Some(page), ..Job::default() });
        app.stack.push(Over { scr: Scr::Page, scroll: Scroller::new(800.0, 0.0), head: Head::default(), leaf: None });
        app
    }

    #[test]
    fn edit_keeps_what_was_changed_with_done_and_nothing_with_the_cross() {
        let _look = violet::faceplate::look::hold_worn();
        let f = Typography::load();
        let mut app = yours();
        let before = app.sheet.clone();
        assert!(matches!(app.act(&f, Hit::Edit), Some(Ask::Open(Scr::Edit))));
        app.open(&f, Scr::Edit);
        app.act(&f, Hit::Field(crate::edit::NAME));
        app.edit.key(violet::keyboard::Key::Char('y'));
        app.act(&f, Hit::Field(crate::edit::KIND));
        app.act(&f, Hit::Kind(0));
        assert_eq!((app.edit.sheet.name.as_str(), app.edit.sheet.category.as_str()), ("Snowy", "Looks"));
        assert!(matches!(app.act(&f, Hit::Back), Some(Ask::Close)));
        app.stack.pop();
        assert_eq!(app.sheet, before, "the cross leaves it as it was");
        // again, and kept: the category goes to the Mac with the rest
        app.act(&f, Hit::Edit);
        app.open(&f, Scr::Edit);
        assert_eq!(app.edit.sheet, before, "it begins with what is there");
        app.act(&f, Hit::Kind(0));
        assert!(matches!(app.act(&f, Hit::Done), Some(Ask::Keep)));
        let told = app.keep().unwrap();
        assert!(told.contains("\"category\":\"Looks\"") && told.contains("\"pictures\":[\"phone.png\"]"), "{told}");
        assert_eq!(app.sheet.category, "Looks");
        assert!(app.keep().is_none(), "nothing changed since");
        // a page without a name cannot be kept
        app.edit.sheet.name = " ".into();
        assert!(app.hit(&f, 320.0, 58.0).is_none());
    }

    #[test]
    fn the_agent_leads_to_what_it_has_just_made() {
        let _look = violet::faceplate::look::hold_worn();
        let f = Typography::load();
        let mine = |id: &str, repo: &str| Mine { id: id.into(), name: id.into(), here: "c".into(), repo: repo.into(), ..Default::default() };
        let mut app = App::new(Index::default(), Installed::default());
        // the Mac has not said yet what was made there: it opens as soon as it has
        app.led(&f, "made/bigger-drops");
        assert_eq!(app.scr(), Scr::Main);
        app.made(vec![mine("night", ""), mine("bigger-drops", "")]);
        app.follow(&f);
        let Scr::Item(n) = app.scr() else { panic!("{:?}", app.scr()) };
        assert_eq!(app.item(n).unwrap().repo, "made/bigger-drops");
        app.follow(&f);
        assert_eq!(app.stack.len(), 1, "led there once");
        // on its way into the store: the page that says so, then the page itself
        app.led(&f, "publish/bigger-drops\tBigger drops");
        assert_eq!((app.scr(), app.job.about.as_str(), app.job.title.as_str()), (Scr::Working, "bigger-drops", "Bigger drops"));
        app.led(&f, "installed\n");
        assert_eq!(app.scr(), Scr::Had);
        // a finger was faster
        app.led(&f, "made/snowfall");
        app.touch(&f, TOUCH_DOWN, 200.0, 300.0, 1_000);
        app.made(vec![mine("snowfall", "")]);
        app.follow(&f);
        assert_eq!(app.scr(), Scr::Main);
    }

    #[test]
    fn what_was_changed_is_on_the_mac_before_it_goes_into_the_store() {
        let _look = violet::faceplate::look::hold_worn();
        let f = Typography::load();
        let mut app = yours();
        let page = app.job.page.clone().unwrap();
        app.keeping = Some(Instant::now());
        assert!(app.act(&f, Hit::Do).is_none() && app.goes, "it waits");
        let shot = |n: &str| crate::job::Shot { name: n.into(), at: format!("/tmp/{n}") };
        let kept = Mine { category: "Looks".into(), shots: vec![shot("phone.png"), shot("phone-2.png")], ..page.clone() };
        assert!(app.heard(Job { page: Some(kept), ..app.job.clone() }), "now it goes");
        assert_eq!((app.sheet.category.as_str(), app.sheet.shots.len(), app.goes, app.keeping.is_none()), ("Looks", 2, false, true));
        // another picture, asked for and come
        app.act(&f, Hit::Edit);
        app.open(&f, Scr::Edit);
        app.edit.taking = Some("Music".into());
        app.heard(Job { state: State::Working, ..app.job.clone() });
        assert!(app.edit.taking.is_some(), "on its way");
        app.heard(Job { state: State::Page, shot: Some(shot("shot-1.png")), ..app.job.clone() });
        assert_eq!((app.edit.sheet.shots.len(), app.sheet.shots.len(), app.edit.taking.is_none()), (3, 2, true), "on the page that is being changed, not yet on the other");
        // or not
        app.edit.taking = Some("Notes".into());
        app.heard(Job { state: State::Failed, message: "Home has no notes.".into(), ..app.job.clone() });
        assert_eq!((app.edit.taking.is_none(), app.edit.why.as_str(), app.edit.sheet.shots.len()), (true, "Home has no notes.", 3));
    }

    /// A phone whose picture was there in time shows it at once. One that stood empty before somebody's eyes takes it in softly, and the
    /// page is drawn until all of it is there, only where the phone is.
    #[test]
    fn a_picture_that_comes_late_fades_in() {
        let _look = violet::faceplate::look::hold_worn();
        let (f, fonts) = (Typography::load(), Fonts::load());
        let mut app = App::new(Index::default(), Installed::default());
        app.index.items = vec![Item { repo: "ann/snow".into(), name: "Snow".into(), picture: "p".into(), ..Item::default() }];
        let red = || Picture::of(vec![0xFFFF_0000; pics::W * pics::H]);
        let seen = |app: &App| {
            let mut cv = Canvas::new(violet::W, violet::H);
            app.draw(&mut cv, &f, &fonts);
            cv.get(360, 600) & 0xFF_FFFF
        };
        // (it came while another page was in front: on the first one its phone would have stood there empty)
        app.open(&f, Scr::Board);
        app.came(&f, "p".into(), red());
        app.stack.clear();
        app.open(&f, Scr::Item(0));
        assert_eq!(seen(&app), 0xFF_0000, "it was there before its page");
        app.pics.clear();
        let empty = seen(&app);
        app.came(&f, "p".into(), red());
        std::thread::sleep(std::time::Duration::from_millis(90));
        let half = seen(&app);
        assert!(half != empty && half != 0xFF_0000 && app.flow(violet::frame::time()), "on its way: {half:x}");
        let rooms = app.rooms(&f).unwrap();
        assert!(rooms.len() == 1 && rooms[0].contains(360, 600) && !rooms[0].contains(360, 60), "{rooms:?}");
        std::thread::sleep(std::time::Duration::from_millis(260));
        assert!(!app.flow(violet::frame::time()) && app.rooms(&f).unwrap().is_empty());
        assert_eq!(seen(&app), 0xFF_0000);
        // whoever wants nothing to move has it at once
        app.pics.clear();
        app.still = true;
        app.came(&f, "p".into(), red());
        assert_eq!(seen(&app), 0xFF_0000);
    }

    /// A store with two changes in it and a picture for each, a page of it open and drawn, and a clock of its own.
    struct Stage<'a> {
        app: App,
        cv: Canvas,
        rooms: Vec<Rect>,
        t: Instant,
        f: &'a Typography,
        fonts: &'a Fonts,
    }
    impl<'a> Stage<'a> {
        fn new(f: &'a Typography, fonts: &'a Fonts, open: impl FnOnce(&mut App)) -> Stage<'a> {
            let mut app = App::new(Index::default(), Installed::default());
            for (n, name) in ["Snow", "Night"].into_iter().enumerate() {
                app.index.items.push(Item { repo: format!("ann/{name}"), commit: "c".repeat(40), name: name.into(), picture: name.into(), checked: true, ..Item::default() });
                let px = (0..pics::W * pics::H).map(|i| if (i % pics::W / 8 + i / pics::W / 8) % 2 == n { 0xFFF0_C040 } else { 0xFF10_2060 }).collect();
                app.pics.insert(name.into(), Picture::of(px));
            }
            (app.paired, app.now) = (true, 90_000_000);
            open(&mut app);
            // (its signs have drawn themselves)
            app.since = Instant::now() - std::time::Duration::from_secs(5);
            // (from here on it is the time of these frames for everything that begins to move, however busy the computer is)
            let t = violet::frame::time();
            violet::frame::stands_at(Some(t));
            let mut stage = Stage { app, cv: Canvas::new(violet::W, violet::H), rooms: Vec::new(), t, f, fonts };
            stage.go(1);
            stage.cv = stage.whole();
            stage
        }
        fn whole(&self) -> Canvas {
            let mut cv = Canvas::new(violet::W, violet::H);
            self.app.draw(&mut cv, self.f, self.fonts);
            cv
        }
        /// So many frames, each drawn as the loop draws it: only where something is another than before. What that was in the last one.
        fn go(&mut self, frames: usize) -> Vec<Rect> {
            let mut drawn = Vec::new();
            for _ in 0..frames {
                self.t += std::time::Duration::from_micros(16_667);
                violet::frame::stands_at(Some(self.t));
                self.app.flow(self.t);
                let now = self.app.rooms(self.f).unwrap_or_else(|| vec![self.cv.bounds()]);
                drawn = now.iter().chain(&self.rooms).copied().collect();
                for part in &drawn {
                    self.cv.set_clip(*part);
                    self.app.draw(&mut self.cv, self.f, self.fonts);
                }
                self.cv.reset_clip();
                self.rooms = now;
            }
            drawn
        }
        fn job(&mut self, state: State, how: &str, about: &str, pct: u8) {
            self.app.job = Job { state, how: how.into(), about: about.into(), pct, ..Job::default() };
            self.cv = self.whole();
        }
        /// How far out of focus the picture on the page's phone is.
        fn blur(&self) -> f32 {
            self.app.page(self.f, self.app.scr()).put.iter().find_map(|q| if let El::Phone { focus, .. } = &q.el { Some(focus.blur) } else { None }).unwrap()
        }
    }

    impl Drop for Stage<'_> {
        fn drop(&mut self) {
            violet::frame::stands_at(None);
        }
    }

    /// (The owner, 25 December, of a key that filled: "all this wave going is ugly"; of another animation: "really soft blur".) The picture
    /// of a change comes into focus with what the Mac says, the key keeps its place and its ground, and only where something is another
    /// than in the frame before is anything drawn; so it always is what the page drawn anew would be.
    #[test]
    fn a_change_comes_into_focus_while_the_mac_builds_it() {
        let _look = violet::faceplate::look::hold_worn();
        let (f, fonts) = (Typography::load(), Fonts::load());
        let mut s = Stage::new(&f, &fonts, |a| a.open(&f, Scr::Item(0)));
        let sharp = s.whole();
        assert!(s.go(30).is_empty() && s.blur() == 0.0, "nothing moves");
        s.job(State::Asked, "install", "ann/Snow", 0);
        s.go(28);
        assert!(s.blur() > 14.0 && s.cv.px[..] == s.whole().px[..], "{}", s.blur());
        let mut last = s.blur();
        for pct in [10, 35, 60, 85, 100] {
            s.job(State::Working, "install", "ann/Snow", pct);
            s.go(60);
            assert!(s.blur() < last && s.cv.px[..] == s.whole().px[..], "{pct}: {last} -> {}", s.blur());
            last = s.blur();
        }
        // it waits for a yes: no figure any more, and still something is missing in the picture
        s.job(State::Allow, "install", "ann/Snow", 100);
        s.go(60);
        assert!(s.blur() < last && s.blur() > 0.4 && s.cv.px[..] == s.whole().px[..], "{}", s.blur());
        s.job(State::Restart, "install", "ann/Snow", 100);
        s.go(90);
        assert!(s.blur() == 0.0 && s.go(20).is_empty() && s.cv.px[..] == s.whole().px[..], "it rests");
        let phone = |cv: &Canvas| (220..1000).step_by(3).flat_map(|y| (184..536).step_by(3).map(move |x| (x, y))).map(|(x, y)| cv.get(x, y)).collect::<Vec<_>>();
        assert!(phone(&s.cv) == phone(&sharp), "dot for dot the picture");
        // the other one is none of that, and a page that comes up in the middle of it shows what is so
        s.job(State::Working, "install", "ann/Snow", 40);
        s.app.open(&f, Scr::Item(1));
        assert_eq!(s.blur(), 0.0);
        s.app.stack.pop();
        s.app.stands(Scr::Item(0));
        assert!((3.0..8.0).contains(&s.blur()), "{}", s.blur());
        // it did not work: the picture is back, and the key says Install again and nothing of a hundred
        s.job(State::Failed, "install", "ann/Snow", 40);
        assert!(matches!(s.app.goals(Scr::Item(0)).pop(), Some((_, Goal::Back(says))) if says.word == "Install"));
        s.go(60);
        assert!(s.blur() == 0.0 && s.go(1).is_empty());
    }

    /// (27 December, the owner, of the flower that grew here: "no character".) While the Mac prepares a change for the store Violet's dots put a phone together: a change is one of the
    /// phone's system. All that moves is where the page says so; when it does not work they let go, get pale and stay so; tried again it begins anew.
    #[test]
    fn what_is_prepared_is_put_together() {
        let _look = violet::faceplate::look::hold_worn();
        let (f, fonts) = (Typography::load(), Fonts::load());
        let mut s = Stage::new(&f, &fonts, |a| {
            a.job = Job { state: State::Asked, how: "publish".into(), about: "bigger-drops".into(), title: "Bigger drops".into(), ..Job::default() };
            a.open(&f, Scr::Working);
        });
        let far = |a: &App| a.making.borrow().as_ref().map(|m| (m.is.borrow().far(), m.is.borrow().moves())).unwrap();
        let ink = |cv: &Canvas| (208..448).flat_map(|y| (240..480).map(move |x| (x, y))).map(|(x, y)| 0xFF - (cv.get(x, y) & 0xFF)).sum::<u32>();
        assert!(s.app.flies(), "her ring comes");
        // (as the loop draws it: that part alone)
        let goes = |s: &mut Stage, frames: usize| {
            for _ in 0..frames {
                s.t += std::time::Duration::from_micros(16_667);
                violet::frame::stands_at(Some(s.t));
                s.app.flow(s.t);
                s.app.breathe(&mut s.cv, &f);
            }
            let whole = s.whole();
            // (the arc of the step that goes on turns by the computer's own clock)
            let steps = 550 * violet::W;
            let off = s.cv.px[..steps].iter().zip(whole.px[..steps].iter()).filter(|(a, b)| (**a & 0xFF).abs_diff(**b & 0xFF) > 2).count();
            assert_eq!(off, 0, "what moved there is not drawn again");
        };
        goes(&mut s, 60);
        let ring = ink(&s.cv);
        s.app.job = Job { state: State::Working, pct: 70, ..s.app.job.clone() };
        s.cv = s.whole();
        goes(&mut s, 700);
        assert!((far(&s.app).0 - 0.7).abs() < 0.02 && ink(&s.cv) > ring / 2 && ring > 20_000, "{:?} {ring} {}", far(&s.app), ink(&s.cv));
        let had = ink(&s.cv);
        s.app.job.state = State::Failed;
        s.app.job.message = "It took too long.".into();
        s.cv = s.whole();
        goes(&mut s, 120);
        assert!(far(&s.app).1 == Moves::Still && !s.app.flies() && ink(&s.cv) < had / 2 && ink(&s.cv) > had / 6, "pale: {had} {}", ink(&s.cv));
        s.app.job = Job { state: State::Asked, pct: 0, ..s.app.job.clone() };
        s.cv = s.whole();
        goes(&mut s, 30);
        assert!(far(&s.app).0 < 0.05 && s.app.flies());
    }

    #[test]
    fn in_a_list_a_light_runs_through_how_much_of_it_is_there() {
        let _look = violet::faceplate::look::hold_worn();
        let (f, fonts) = (Typography::load(), Fonts::load());
        let mut s = Stage::new(&f, &fonts, |a| a.open(&f, Scr::Cat(6)));
        s.job(State::Working, "install", "ann/Snow", 47);
        let shares = |a: &App| a.page(&f, a.scr()).put.iter().filter_map(|q| if let El::Row { trail: Trail::Share(share), first, .. } = &q.el { Some((first.clone(), *share)) } else { None }).collect::<Vec<_>>();
        assert_eq!(shares(&s.app), [("Snow".to_string(), 0.47)]);
        let (mut lit, mut rest) = (0, 0);
        for _ in 0..240 {
            match &s.go(1)[..] {
                [] => rest += 1,
                all => {
                    lit += 1;
                    assert!(all.iter().all(|r| r.height() == 80 && r.width() < 160), "that small key and nothing else: {all:?}");
                }
            }
            assert!(s.cv.px[..] == s.whole().px[..]);
        }
        assert!(lit > 190 && rest > 20, "it runs through it and rests: {lit} {rest}");
        // (while it is taken off, too.) Whoever wants nothing to move only reads it
        s.app.still = true;
        s.go(1);
        assert!((0..60).all(|_| s.go(1).is_empty()));
    }

    /// The key at the foot of what one made has a light in it as well, and is drawn again for it. Its pictures stay as people will see them.
    #[test]
    fn what_goes_into_the_store_says_so_at_the_foot_of_its_page() {
        let _look = violet::faceplate::look::hold_worn();
        let (f, fonts) = (Typography::load(), Fonts::load());
        let mut s = Stage::new(&f, &fonts, |a| *a = yours());
        (s.app.still, s.app.job.state, s.app.job.pct) = (false, State::Working, 30);
        s.cv = s.whole();
        let mut drawn = 0;
        for _ in 0..120 {
            let parts = s.go(1);
            assert!(parts.iter().all(|r| r.y0 >= (page::FOOT_KEY * 2.0) as i32 - 24), "{parts:?}");
            drawn += usize::from(!parts.is_empty());
            assert!(s.cv.px[..] == s.whole().px[..]);
        }
        assert!(drawn > 60 && s.blur() == 0.0, "{drawn}");
    }

    /// Time Machine: the phone one goes back to comes into focus, wherever the wheel has it, and none of the others.
    #[test]
    fn the_day_one_goes_back_to_comes_into_focus() {
        let _look = violet::faceplate::look::hold_worn();
        let (f, fonts) = (Typography::load(), Fonts::load());
        let mut s = Stage::new(&f, &fonts, |a| {
            a.time.fill((0..3).map(|n| Moment { at: 90_000_000 - 3600 * n as i64, list: vec![(Ref { repo: if n == 1 { "ann/Snow" } else { "ann/Night" }.into(), commit: "c".into() }, format!("{n}"), "dots".into())] }).collect());
            a.time.start(1);
            a.deepen(true);
            a.open(&f, Scr::Time);
        });
        let screen = |cv: &Canvas| (400..900).step_by(7).flat_map(|y| (220..500).step_by(7).map(move |x| (x, y))).map(|(x, y)| cv.get(x, y)).collect::<Vec<_>>();
        let sharp = screen(&s.cv);
        s.job(State::Working, "back", &(90_000_000i64 - 3600).to_string(), 20);
        s.go(60);
        assert!(screen(&s.cv) != sharp && s.cv.px[..] == s.whole().px[..], "out of focus");
        // turned on to another day that one is as it is, and back there it still is not
        let there = screen(&s.cv);
        s.app.time.start(2);
        let other = screen(&s.whole());
        s.app.job = Job::default();
        assert!(other == screen(&s.whole()));
        s.app.time.start(1);
        s.job(State::Working, "back", &(90_000_000i64 - 3600).to_string(), 20);
        assert!(screen(&s.cv) == there);
        s.job(State::Restart, "back", &(90_000_000i64 - 3600).to_string(), 100);
        s.go(90);
        assert!(screen(&s.cv) == sharp && s.go(20).is_empty() && s.cv.px[..] == s.whole().px[..], "and then it is that day");
    }

    #[test]
    fn a_finger_turns_the_pictures_of_a_page_and_a_tap_goes_on_when_one_fills_the_screen() {
        let _look = violet::faceplate::look::hold_worn();
        let f = Typography::load();
        let mut app = App::new(Index::default(), Installed::default());
        app.still = true;
        app.index.items = vec![Item { repo: "ann/snow".into(), name: "Snow".into(), picture: "https://x/phone.png".into(), more: 2, checked: true, ..Item::default() }];
        app.open(&f, Scr::Item(0));
        assert_eq!(app.all_pictures().len(), 3);
        let drag = |app: &mut App, dx: f32, ms: u64| {
            app.touch(&f, TOUCH_DOWN, 200.0, 300.0, 1_000);
            for k in 1..=8 {
                app.touch(&f, TOUCH_MOVE, 200.0 + dx * k as f32 / 8.0, 302.0, 1_000 + ms * 125 * k);
            }
            let ask = app.touch(&f, TOUCH_UP, 200.0 + dx, 302.0, 1_000 + ms * 1000 + 100);
            assert!(ask.is_none());
        };
        drag(&mut app, -60.0, 900);
        assert_eq!(app.turn.target, 0.0, "a little and slow: it comes back");
        app.turn.set(0.0);
        drag(&mut app, -60.0, 60);
        assert_eq!(app.turn.target, 1.0, "a flick");
        app.turn.set(1.0);
        drag(&mut app, -200.0, 900);
        assert_eq!((app.turn.target, app.full_picture().as_deref()), (2.0, Some("https://x/phone-3.png")));
        app.turn.set(2.0);
        drag(&mut app, -100.0, 60);
        assert_eq!(app.turn.target, 2.0, "there is no fourth");
        app.turn.set(0.0);
        // a tap fills the screen with it; there a tap goes on, and after the last back
        app.touch(&f, TOUCH_DOWN, 200.0, 300.0, 1_000);
        assert!(matches!(app.touch(&f, TOUCH_UP, 200.0, 300.0, 50_000), Some(Ask::Open(Scr::Full))));
        app.open(&f, Scr::Full);
        let tap = |app: &mut App| app.hit(&f, 200.0, 400.0).map(|h| h.0).and_then(|h| app.act(&f, h));
        assert!(tap(&mut app).is_none() && tap(&mut app).is_none());
        assert_eq!(app.full_picture().as_deref(), Some("https://x/phone-3.png"));
        assert!(matches!(tap(&mut app), Some(Ask::Close)));
        app.turn.set(0.0);
        assert!(matches!(app.hit(&f, 34.0, 58.0), Some((Hit::Back, _))), "the cross, always");
    }

    #[test]
    fn a_star_changes_the_figure_at_once() {
        let _look = violet::faceplate::look::hold_worn();
        let f = Typography::load();
        let mut app = App::new(Index { github: true, ..Index::default() }, Installed::default());
        app.index.items = vec![Item { repo: "ann/snow".into(), name: "Snow".into(), stars: 41.0, checked: true, ..Item::default() }];
        app.open(&f, Scr::Item(0));
        assert!(matches!(app.act(&f, Hit::Star), Some(Ask::Violet)), "GitHub is on the Mac");
        app.paired = true;
        let figure = |a: &App| a.page(&f, a.scr()).put.into_iter().find_map(|q| if let El::Figures(v) = q.el { Some(v[0].0.clone()) } else { None }).unwrap();
        assert!(app.act(&f, Hit::Star).is_none());
        assert_eq!((figure(&app).as_str(), app.stars.given("ann/snow")), ("42", true));
        app.act(&f, Hit::Star);
        assert_eq!((figure(&app).as_str(), app.stars.given("ann/snow")), ("41", false));
        // it stands beside the key that installs
        let row: Vec<f32> = app.page(&f, app.scr()).put.iter().filter(|q| matches!(q.el, El::Star(_)) || matches!(q.hit, Some(Hit::Do))).map(|q| q.y).collect();
        assert!(row.len() == 2 && row[0] == row[1], "{row:?}");
        // from a service nobody counts them
        app.index.github = false;
        assert_eq!(figure(&app), "\u{2013}");
    }

    #[test]
    fn the_phone_in_front_and_the_line_in_the_middle_are_the_same_change() {
        let _look = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio")]));
        let f = Typography::load();
        let mut app = App::new(Index::default(), Installed::default());
        app.still = true;
        let colours = [0xFFC03020u32, 0xFF20A040, 0xFF3050D0, 0xFFD0B020];
        let names = ["Night", "Snowfall", "Warm paper", "Springy apps"];
        for (n, (name, c)) in names.iter().zip(colours).enumerate() {
            app.index.items.push(Item { repo: format!("a/{n}"), name: name.to_string(), picture: format!("p{n}"), ..Item::default() });
            app.pics.insert(format!("p{n}"), Picture::of(vec![c; pics::W * pics::H]));
        }
        app.now = 90_000_000;
        app.time.fill((0..4).map(|n| Moment { at: 90_000_000 - 3600 * n as i64, list: vec![(Ref { repo: format!("a/{n}"), commit: "c".into() }, names[n].into(), "dots".into())] }).collect());
        app.deepen(true);
        app.stack.push(Over { scr: Scr::Time, scroll: Scroller::new(800.0, 0.0), head: Head::default(), leaf: None });
        let shot = |app: &App| {
            let mut cv = Canvas::new(violet::W, violet::H);
            app.draw(&mut cv, &f, &Fonts::load());
            cv
        };
        // the wheel's middle line at each stop, as it stands there at rest
        let line = |cv: &Canvas| (612 * 2..668 * 2).flat_map(|y| (72..440).map(move |x| (x, y))).map(|(x, y)| cv.get(x, y)).collect::<Vec<_>>();
        let mut lines = Vec::new();
        for n in 0..4 {
            app.time.start(n);
            let cv = shot(&app);
            assert_eq!(cv.get(360, 620) & 0xFF_FFFF, colours[n] & 0xFF_FFFF, "stop {n}: its phone");
            lines.push(line(&cv));
        }
        assert!((0..4).all(|a| (0..a).all(|b| lines[a] != lines[b])), "each says its own name");
        // pulled by a finger over one stop and let go, both have gone on by one
        app.time.start(1);
        app.time.touch(TOUCH_DOWN, 180.0, 640.0, 1_000);
        app.time.touch(TOUCH_MOVE, 180.0, 640.0 - 40.0, 500_000);
        app.time.touch(TOUCH_UP, 180.0, 640.0 - 40.0, 900_000);
        let mut t = violet::frame::time();
        for _ in 0..200 {
            t += std::time::Duration::from_millis(16);
            app.time.advance(t);
        }
        let cv = shot(&app);
        assert_eq!((app.time.chosen(), cv.get(360, 620) & 0xFF_FFFF), (2, colours[2] & 0xFF_FFFF));
        assert!(line(&cv) == lines[2]);
        // what is drawn again while it turns is all that changed
        app.time.start(1);
        let mut part = shot(&app);
        app.time.touch(TOUCH_DOWN, 180.0, 640.0, 1_000);
        app.time.touch(TOUCH_MOVE, 180.0, 618.0, 500_000);
        let r = app.time.part().expect("the key says the same");
        part.set_clip(r);
        app.draw(&mut part, &f, &Fonts::load());
        assert!(part.px[..] == shot(&app).px[..]);
        app.time.start(0);
        assert!(app.time.part().is_none(), "its key says something else: all of it");
    }

    /// The owner, 25 December: icon sets in the OS Store, "so I can test the OS store with some things and also see how the time machine
    /// works". No Mac is paired in all of this, and nothing restarts.
    #[test]
    fn what_comes_with_the_phone_is_put_on_at_once_and_time_machine_brings_an_earlier_day_back() {
        use violet::faceplate::{look, sets};
        let _look = look::hold_worn();
        look::wear(look::settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio"), ("iconTheme", "rough")]));
        let f = Typography::load();
        let mut app = App::new(Index::default(), Installed::default());
        app.bring(ships::items());
        app.still = true;
        app.now = 90_000_000;
        app.time.learn(&Installed::default(), 100, 100);
        // they are in the store while its list is still on its way, and the list does not take them out
        let firsts = |a: &App, scr| a.page(&f, scr).put.into_iter().filter_map(|q| if let El::Row { first, .. } = q.el { Some(first) } else { None }).collect::<Vec<_>>();
        let phones: Vec<_> = app.page(&f, Scr::Main).put.into_iter().filter_map(|q| if let El::Phone { first, .. } = q.el { Some(first) } else { None }).collect();
        assert_eq!(phones, newest(&["Smoke", "Hill", "Slim", "At your thumb"])[..4]);
        let snow = Item { repo: "ann/snow".into(), commit: "c".repeat(40), name: "Snow".into(), checked: true, ..Item::default() };
        app.learn(Index { items: vec![snow.clone()], github: true });
        assert!(app.index.items.len() == ships::items().len() + 1 && app.knows(&Index { items: vec![snow], github: true }), "the same list again is nothing new");
        // the page of one: a key, no figures nobody has counted, no star
        let words = |a: &mut App| {
            a.flow(violet::frame::time());
            a.page(&f, a.scr()).put.into_iter().find_map(|q| if let El::Arrival(k, _) = q.el { Some((k.says().word.clone(), q.hit.is_some())) } else { None }).unwrap()
        };
        let put = |app: &mut App, name: &str| {
            app.open(&f, Scr::Item(app.index.items.iter().position(|i| i.name == name).unwrap() as u16));
            let page = app.page(&f, app.scr());
            assert!(!page.put.iter().any(|q| matches!(q.el, El::Figures(_) | El::Star(_) | El::Tree(_))));
            assert_eq!(words(app), ("Install".to_string(), true));
            let Some(Ask::Wear(form, false)) = app.act(&f, Hit::Do) else { panic!("at once, without the Mac") };
            app.wear(&f, &[form], false, false);
            assert_eq!(words(app), ("On your phone".to_string(), false));
            app.stack.pop();
        };
        put(&mut app, "Loop");
        put(&mut app, "Crayon");
        assert_eq!((sets::on(), app.installed.own().map(|c| c.name.as_str()).collect::<Vec<_>>()), (Some("crayon"), vec!["Crayon"]), "one takes the place of the other");
        put(&mut app, "Slim");
        assert_eq!((look::look().settings.get("control"), app.installed.own().map(|c| c.name.as_str()).collect::<Vec<_>>()), ("slim", vec!["Crayon", "Slim"]), "another part of the phone: both");
        put(&mut app, "Hill");
        assert_eq!((look::look().settings.get("control"), app.installed.own().map(|c| c.name.as_str()).collect::<Vec<_>>()), ("hill", vec!["Crayon"]), "the phone's own is no change");
        assert_eq!(app.installed.with(&Item { repo: "a/b".into(), ..Item::default() }).len(), 1, "the Mac builds the change alone");
        // each is a step of Time Machine, with Home as it was then
        let steps = |a: &App| a.time.moments().iter().enumerate().map(|(n, m)| (a.time.called(n)[0].clone(), a.picture_of(m))).collect::<Vec<_>>();
        let step = |n: &str, p: &str| (n.to_string(), p.to_string());
        assert_eq!(steps(&app), [step("Without Slim", "icons/crayon.png"), step("Slim", "own.control/slim.png"), step("Crayon", "icons/crayon.png"), step("Loop", "icons/loop.png"), step("Violet as it came", "home")]);
        // three steps back: the question, its key, and the old set is on again, with a new step in front
        app.open(&f, Scr::Time);
        app.time.start(3);
        assert!(app.act(&f, Hit::Go).is_none() && app.time.asking(), "it asks, and needs no Mac for it");
        std::thread::sleep(std::time::Duration::from_millis(500));
        let mut t = violet::frame::time();
        for _ in 0..90 {
            t += std::time::Duration::from_millis(16);
            app.time.advance(t);
        }
        assert!(app.touch(&f, TOUCH_DOWN, 264.0, 750.0, 0).is_none());
        let Some(Ask::WearAgain(forms)) = app.touch(&f, TOUCH_UP, 264.0, 750.0, 0) else { panic!("not the key that goes back") };
        app.wear(&f, &forms, false, false);
        assert_eq!(sets::on(), Some("loop"));
        assert_eq!(steps(&app).iter().map(|s| s.0.as_str()).collect::<Vec<_>>(), ["Loop", "Without Slim", "Slim", "Crayon", "Loop", "Violet as it came"]);
        for _ in 0..200 {
            t += std::time::Duration::from_millis(16);
            app.time.advance(t);
        }
        assert_eq!((app.time.chosen(), app.time.asking()), (0, false), "the phones rode on to what is there now");
        // where something only went it is Home one sees, and not what came before that
        put(&mut app, "Slim");
        app.wear(&f, &[ships::without("icons/loop").unwrap()], true, false);
        assert_eq!(steps(&app)[..2], [step("Without Loop", "home"), step("Slim", "own.control/slim.png")]);
        assert_eq!(app.time.moments().iter().take(3).map(|m| app.home_of(m)).collect::<Vec<_>>(), ["home", "icons/loop.png", "icons/loop.png"]);
        put(&mut app, "Loop");
        app.wear(&f, &[ships::without("own.control/slim").unwrap()], true, false);
        // taken off in the list behind it, Violet's own icons are back
        app.open(&f, Scr::Had);
        assert_eq!(firsts(&app, Scr::Had), ["Loop"]);
        let Some(Ask::Wear(form, true)) = app.act(&f, Hit::Remove(0)) else { panic!("off at once") };
        app.still = false;
        let before = app.page(&f, Scr::Had).height;
        app.wear(&f, &[form], true, false);
        let mut t = violet::frame::time();
        assert_eq!((sets::on(), look::look().settings.get("iconTheme")), (None, "rough"));
        // its row closes, and nothing jumps on the way
        let (mut last, mut far) = (app.page(&f, Scr::Had).height, 0.0f32);
        assert!((last - before).abs() < 0.5 && firsts(&app, Scr::Had) == ["Loop"], "at first it stands there as it stood: {before} {last}");
        for _ in 0..90 {
            t += std::time::Duration::from_millis(16);
            app.flow(t);
            let now = app.page(&f, Scr::Had).height;
            (far, last) = (far.max((now - last).abs()), now);
        }
        assert!(!app.closes() && firsts(&app, Scr::Had).is_empty() && far < 16.0, "{far}");
        look::wear(look::Settings::default());
    }

    /// The store with what comes with the phone in it, on a phone nobody chose anything on.
    fn shop(open: &str, f: &Typography) -> App {
        use violet::faceplate::look;
        look::wear(look::settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio"), ("iconTheme", "rough")]));
        let mut app = App::new(Index { github: true, ..Index::default() }, Installed::default());
        app.bring(ships::items());
        (app.now, app.loading) = (90_000_000, false);
        app.time.learn(&Installed::default(), 100, 100);
        if !open.is_empty() {
            app.open(f, Scr::Item(app.index.items.iter().position(|i| i.name == open).unwrap() as u16));
        }
        let all: Vec<u16> = (0..app.index.items.len() as u16).collect();
        for name in app.wanted(&all).into_iter().chain(app.index.items.iter().map(|i| i.picture.clone()).collect::<Vec<_>>()) {
            app.pics.insert(name.clone(), ships::picture(&name).unwrap());
        }
        app
    }
    /// The keys on the page in front, each by its word, where it is and what presses it.
    /// Those that are there on every phone, and before them the round keys, and the volume in its card where the look has a setting for it (ships.rs).
    fn newest(all: &[&'static str]) -> Vec<&'static str> {
        ["Round keys"].into_iter().chain(ships::form("own.volume/card").map(|_| "Volume card")).chain(all.iter().copied()).collect()
    }
    fn keys(app: &App, f: &Typography) -> Vec<(String, [f32; 2], Option<Hit>)> {
        let word = |q: &page::Put<Hit, Own>| match &q.el {
            El::Key { says, .. } if !says.ring => Some(says.word.clone()),
            El::Arrival(a, _) => Some(a.says().word.clone()),
            El::Own(Own::Turns(..)) => Some("turns".into()),
            _ => None,
        };
        app.page(f, app.scr()).put.iter().filter_map(|q| Some((word(q)?, [q.x, q.w], q.hit))).collect()
    }
    fn says(app: &App, f: &Typography) -> Vec<String> {
        app.page(f, app.scr()).put.into_iter().filter_map(|q| if let El::Centre(s, _) = q.el { Some(s) } else { None }).collect()
    }

    /// (The owner, 26 December: "so the OS Store is not as empty".) The first page has whole phones under New, two in a row, what came last first (27 December: "put 630 Smoke … in the OS Store"); what is on the
    /// phone says so.
    #[test]
    fn the_first_page_is_full_of_phones() {
        let _look = violet::faceplate::look::hold_worn();
        let f = Typography::load();
        let mut app = shop("", &f);
        let page = app.page(&f, Scr::Main);
        let phones: Vec<_> = page.put.iter().filter_map(|q| if let El::Phone { first, second, .. } = &q.el { Some((first.as_str(), second.as_str(), q.x, q.y)) } else { None }).collect();
        assert_eq!(phones.iter().map(|p| p.0).collect::<Vec<_>>(), newest(&["Smoke", "Hill", "Slim", "At your thumb"])[..4]);
        assert!(phones.iter().all(|p| p.1 == if p.0 == "Hill" { "On your phone" } else { "@Leanderlorenzo" }), "{phones:?}");
        assert!(phones[0].3 == phones[1].3 && phones[2].3 == phones[3].3 && phones[2].3 > phones[0].3 && phones[0].2 < phones[1].2, "two in a row: {phones:?}");
        assert!(!page.put.iter().any(|q| matches!(q.el, El::Row { .. })), "and nothing has to be said before them");
        // Time Machine is a key at the foot of the glass, wherever the page is
        for off in [0.0, 300.0, page.max()] {
            app.front.set(off);
            assert_eq!(app.hit(&f, 180.0, 756.0), Some((Hit::Time, false)), "{off}");
        }
        assert_eq!(app.act(&f, Hit::Time), Some(Ask::Open(Scr::Time)));
        app.front.set(0.0);
        assert_eq!((app.hit(&f, 34.0, 66.0), app.act(&f, Hit::Board)), (Some((Hit::Board, true)), Some(Ask::Open(Scr::Board))));
        // and its head, when it is there: both keys and the search are where they are wherever the page is, what is under them is not touched there, and one can push the page from them
        for off in [0.0, 300.0, page.max()] {
            app.front.set(off);
            assert_eq!([(34.0, 66.0), (326.0, 66.0), (180.0, 122.0)].map(|(x, y)| app.hit(&f, x, y)), [Hit::Board, Hit::Plus, Hit::Search].map(|h| Some((h, true))), "{off}");
        }
        app.front.set(0.0);
        // New, then the categories; and each category that has something of it
        let parts: Vec<String> = page.put.iter().filter_map(|q| if let El::Part(name, _) = &q.el { Some(name.clone()) } else { None }).collect();
        assert_eq!(parts, ["New", "Categories"]);
        let in_ = |k: u8| app.page(&f, Scr::Cat(k)).put.into_iter().filter_map(|q| if let El::Phone { first, .. } | El::Row { first, .. } = q.el { Some(first) } else { None }).collect::<Vec<_>>();
        assert_eq!([in_(0), in_(1), in_(2)], [newest(&["Smoke", "Hill", "Slim", "Loop", "Crayon", "Pebble", "Thread"]), vec![], vec!["At your thumb", "From below", "At the side"]]);
        assert_eq!(in_(6).len(), ships::items().len(), "all that is new");
    }

    /// (The owner, 27 December: "I want that to be in our Tell-Violet scribble, rough sketched marker".) The clock in Time Machine's key draws itself as the store comes, moves a little and rests; it and the word are
    /// in the middle of the key, and once it rests nothing of the store is drawn again.
    #[test]
    fn the_clock_in_time_machines_key_draws_itself_once_and_rests() {
        let _look = violet::faceplate::look::hold_worn();
        let (f, fonts) = (Typography::load(), Fonts::load());
        let mut app = shop("", &f);
        let mut at = |t: f32| {
            app.since = Instant::now() - std::time::Duration::from_secs_f32(t);
            let mut cv = Canvas::new(violet::W, violet::H);
            app.draw(&mut cv, &f, &fonts);
            app.since = Instant::now() - std::time::Duration::from_secs_f32(t);
            (cv, app.breathe(&mut Canvas::new(violet::W, violet::H), &f))
        };
        let [left, top] = App::machine_sign(&f, [X, page::FOOT_KEY, W]);
        let sign = st::rect(left, top, PAST, PAST);
        let ink = |cv: &Canvas| (sign.y0..sign.y1).flat_map(|y| (sign.x0..sign.x1).map(move |x| (x, y))).map(|(x, y)| cv.get(x, y) & 255).sum::<u32>();
        let drawn: Vec<u32> = [0.05, 0.25, 0.45, 0.8].map(|t| ink(&at(t).0)).into();
        assert!(drawn[0] > 0 && drawn.windows(2).all(|w| w[1] > w[0] + 4_000), "{drawn:?}");
        assert!(at(0.3).1.contains(sign.x0 + 20, sign.y0 + 20) && at(6.0).1.is_empty(), "drawn again while it moves, and not after that");
        let rests = at(6.0).0;
        assert!(rests.px[..] == at(9.0).0.px[..]);
        let lit: Vec<i32> = (40..680).filter(|x| (sign.y0 - 4..sign.y1 + 4).any(|y| rests.get(*x, y) & 255 > 100)).collect();
        let (a, b) = (lit[0] - 24, 696 - lit[lit.len() - 1]);
        assert!((a - b).abs() <= 3, "in the middle: {a} and {b} from its ends");
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
    }

    /// In a list of three across nothing is cut under a phone: a long name takes both lines, a maker's stands there whole or not at all. (26 December, seen in the
    /// emulator: "Violet as it ca…".)
    #[test]
    fn no_name_is_cut_under_a_small_phone() {
        let _look = violet::faceplate::look::hold_worn();
        let f = Typography::load();
        let mut app = shop("", &f);
        let long = "Droplets on every page"; // (22 letters; 24 is the most a name has)
        let item = |name: &str, by: &str| Item { repo: format!("{by}/{name}"), commit: "c".repeat(40), name: name.into(), by: by.into(), category: "Looks".into(), checked: true, ..Item::default() };
        app.index.items.extend([item(long, "ann"), item("Snow", "ann"), item("Night", "somebody-with-a-long-name")]);
        app.three = true;
        let looks: Vec<[String; 2]> = app.page(&f, Scr::Cat(0)).put.into_iter().filter_map(|q| if let El::Phone { first, second, .. } = q.el { Some([first, second]) } else { None }).collect();
        for line in looks.iter().flatten().flat_map(|l| l.split('\n')) {
            assert_eq!(f.fit(p::body(), line, page::under(page::THREE)), *line, "cut");
        }
        let says = |name: &str| looks.iter().find(|l| l[0].replace('\n', " ") == name).map(|l| l[1].as_str());
        assert_eq!([says("Hill"), says("Slim"), says(long), says("Snow"), says("Night")], [Some("On your phone"), Some(""), Some(""), Some("@ann"), Some("")]);
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
    }

    /// What has to be said stands before everything else in the store, and only then: what a new Violet came without, what the Mac works on and how far, that one restart is missing, and
    /// what there is a newer one of. All of that was on Installed, which is no place any more.
    #[test]
    fn what_has_to_be_said_stands_first_in_the_store() {
        let _look = violet::faceplate::look::hold_worn();
        let f = Typography::load();
        let mut app = shop("", &f);
        let said = |a: &App| -> Vec<String> {
            let page = a.page(&f, Scr::Main);
            let new = page.put.iter().find(|q| matches!(&q.el, El::Part(n, _) if n == "New")).unwrap().y;
            assert!(new == 168.0 || page.put.iter().filter(|q| q.y + q.h <= new && q.y > 148.0).all(|q| q.y >= 168.0 && new >= q.y + q.h + 28.0), "with room over and under it");
            page.put.into_iter().filter(|q| q.y > 148.0 && q.y < new).filter_map(|q| match q.el {
                El::Row { first, second, trail, .. } => Some(format!("{first} | {second} | {}", match trail { Trail::Pill(w, _) => w.to_string(), Trail::Share(s) => format!("{:.0}%", s * 100.0), _ => String::new() })),
                El::Text(lines, _) => Some(lines.join(" ")),
                El::Key { says, .. } => Some(format!("[{}]", says.word)),
                El::Arrival(a, _) => Some(format!("[{}]", a.says().word)),
                _ => None,
            }).collect()
        };
        assert!(said(&app).is_empty(), "nothing");
        // the Mac works on one: how far it is, and it leads to its page
        let snow = Item { repo: "ann/snow".into(), commit: "b".repeat(40), name: "Snow".into(), sign: "flake".into(), checked: true, ..Item::default() };
        app.learn(Index { items: vec![snow], github: true });
        app.job = Job { state: State::Working, how: "install".into(), about: "ann/snow".into(), title: "Snow".into(), pct: 40, ..Job::default() };
        assert_eq!(said(&app), ["Snow | Installing | 40%"]);
        assert!(matches!(app.hit(&f, 100.0, 210.0), Some((Hit::Item(n), true)) if app.item(n).unwrap().name == "Snow"));
        app.job.state = State::Restart;
        assert_eq!(said(&app), ["Snow | There after the restart | ", "[Restart]"]);
        assert_eq!(app.act(&f, Hit::Done), Some(Ask::Restart));
        // it is there, and its maker has a newer one
        app.job = Job::default();
        app.paired = true;
        app.installed.changes.push(data::Kept { at: Ref { repo: "ann/snow".into(), commit: "a".repeat(40) }, name: "Snow".into(), ..Default::default() });
        app.time.learn(&app.installed, 200, 200);
        assert_eq!(said(&app), ["Snow | There is a new one | Update"]);
        // a new Violet came, without it
        app.installed = Installed::default();
        app.time.learn(&app.installed, 300, 300);
        app.stands(Scr::Main);
        assert_eq!(said(&app), ["Violet is new on this phone. Snow is not on it yet.", "[Put it back]"]);
        assert!(matches!(app.act(&f, Hit::Again), Some(Ask::Build { how: AGAIN, .. })));
        app.led(&f, "installed");
        assert_eq!(app.scr(), Scr::Main, "Home leads there with that");
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
    }

    /// The page of a change says that it is on the phone and takes it off, whoever made it; and never where a finger has just installed it.
    #[test]
    fn what_is_on_the_phone_is_taken_off_on_its_own_page() {
        let _look = violet::faceplate::look::hold_worn();
        let f = Typography::load();
        let mut app = shop("", &f);
        app.paired = true;
        let snow = Item { repo: "ann/snow".into(), commit: "a".repeat(40), name: "Snow".into(), checked: true, ..Item::default() };
        app.learn(Index { items: vec![snow], github: true });
        let open = |a: &mut App, name: &str| {
            a.stack.clear();
            a.open(&f, Scr::Item(a.index.items.iter().position(|i| i.name == name).unwrap() as u16));
        };
        open(&mut app, "Snow");
        assert_eq!(keys(&app, &f), [("Install".to_string(), [84.0, 268.0], Some(Hit::Do))]);
        let key = app.page(&f, app.scr()).put.iter().find(|q| matches!(q.el, El::Arrival(..))).unwrap().y;
        app.installed.changes.push(data::Kept { at: Ref { repo: "ann/snow".into(), commit: "a".repeat(40) }, name: "Snow".into(), ..Default::default() });
        app.stands(app.scr());
        assert_eq!(keys(&app, &f), [("On your phone".to_string(), [84.0, 268.0], None), ("Remove".into(), [8.0, 344.0], Some(Hit::Remove(0)))]);
        assert!(app.hit(&f, 200.0, key + 30.0).is_none(), "where it was installed a second tap does nothing");
        let Some(Ask::Build { how: "remove", about, list, .. }) = app.act(&f, Hit::Remove(0)) else { panic!() };
        assert_eq!((about.as_str(), list.len()), ("ann/snow", 0));
        app.job = Job { state: State::Working, how: "remove".into(), about: "ann/snow".into(), ..Job::default() };
        app.stands(app.scr());
        assert_eq!(keys(&app, &f).iter().map(|k| k.0.as_str()).collect::<Vec<_>>(), ["Removing"]);
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
    }

    /// (The owner, 28 December: "the try and install button in the OS store should be below each other".) Install on the page of something that comes with the phone: it is on, the line goes out at the left and what was theirs is yours; the key
    /// says so, and the one under it, 4 from it and as wide, takes it off, both where they were. Taken back at the phone's top edge all of it is as it was. Each frame is drawn only where something is another.
    #[test]
    fn put_on_the_line_goes_out_and_the_keys_stay_where_they_are() {
        let _look = violet::faceplate::look::hold_worn();
        let (f, fonts) = (Typography::load(), Fonts::load());
        let mut s = Stage::new(&f, &fonts, |a| *a = shop("Slim", &f));
        assert!(matches!(s.app.seam(), Some((seam, _)) if seam.there() && seam.yours == "own.control/hill.png+"));
        let pair = vec![("Install".to_string(), [8.0, 344.0], Some(Hit::Do)), ("Try".to_string(), [8.0, 344.0], Some(Hit::Try))];
        let tops = |a: &App| a.page(&f, a.scr()).put.iter().filter(|q| matches!(q.el, El::Arrival(..))).map(|q| q.y).collect::<Vec<_>>();
        let stand = tops(&s.app);
        assert_eq!(stand[1] - stand[0], st::KEY_H + st::GAP, "Install first, Try under it");
        assert_eq!((keys(&s.app, &f), says(&s.app, &f)), (pair.clone(), vec!["A narrow control center".to_string(), "No restart needed".into()]));
        assert!(s.go(40).is_empty(), "nothing moves by itself");
        let Some(Ask::Wear(form, false)) = s.app.act(&f, Hit::Do) else { panic!() };
        s.app.wear(&f, &[form], false, false);
        s.cv = s.whole();
        let mut seen = Vec::new();
        for _ in 0..60 {
            s.go(1);
            assert!(s.cv.px[..] == s.whole().px[..], "what is drawn is all that changed");
            seen.push((s.app.seam().unwrap().0.there(), keys(&s.app, &f)));
        }
        assert_eq!(seen[59], (false, vec![("On your phone".to_string(), [8.0, 344.0], None), ("Remove".to_string(), [8.0, 344.0], Some(Hit::Remove(0)))]));
        assert_eq!(tops(&s.app), stand);
        assert!(matches!(s.app.act(&f, Hit::Remove(0)), Some(Ask::Wear(form, true)) if form.value == "hill"));
        assert!(says(&s.app, &f)[1].starts_with("Since "));
        assert!(s.go(20).is_empty());
        // the phone is the picture of theirs alone, in the place it had
        let phone = s.app.page(&f, s.app.scr()).put.into_iter().find_map(|q| if let El::Phone { pic, .. } = q.el { Some((pic, [q.x, q.y, q.w])) } else { None }).unwrap();
        assert_eq!(phone, ("own.control/slim.png+".to_string(), [78.0, 16.0 + p::BELOW, 204.0]));
        // Home took it back: the look is another one, and the store looks again
        violet::faceplate::look::put_on("control", "hill");
        s.app.worn(&f, 90_000_100);
        s.cv = s.whole();
        for _ in 0..70 {
            s.go(1);
            assert!(s.cv.px[..] == s.whole().px[..]);
        }
        assert_eq!(keys(&s.app, &f), pair);
        assert!(s.app.seam().unwrap().0.there() && s.go(20).is_empty());
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
    }

    /// Back on what the phone came with, its page has one key: the other goes where it stands, with the line under it, and what is under both closes up; nothing jumps, and nothing goes back.
    #[test]
    fn where_there_is_nothing_to_take_off_the_room_of_the_second_key_closes() {
        let _look = violet::faceplate::look::hold_worn();
        let (f, fonts) = (Typography::load(), Fonts::load());
        let mut s = Stage::new(&f, &fonts, |a| {
            *a = shop("", &f);
            a.wear(&f, &[ships::form("own.control/slim").unwrap()], false, false);
            a.open(&f, Scr::Item(a.index.items.iter().position(|i| i.name == "Hill").unwrap() as u16));
        });
        let text = |a: &App| a.page(&f, a.scr()).put.iter().find(|q| matches!(q.el, El::Text(..))).unwrap().y;
        assert_eq!((keys(&s.app, &f).len(), text(&s.app).floor()), (2, 811.0), "under two keys and their line the text begins below the glass");
        let Some(Ask::Wear(form, false)) = s.app.act(&f, Hit::Do) else { panic!() };
        s.app.wear(&f, &[form], false, false);
        assert_eq!(says(&s.app, &f)[1], "No restart needed", "nothing is said before its key is gone");
        s.cv = s.whole();
        let mut at = vec![text(&s.app)];
        for n in 0..50 {
            s.go(1);
            assert!(s.cv.px[..] == s.whole().px[..], "what is drawn is all that changed");
            at.push(text(&s.app));
            if let Some(dir) = std::env::var_os("OSSTORE_SHOTS") {
                crate::shot(&s.cv, std::path::Path::new(&dir), &format!("second-{n:02}"));
            }
        }
        assert!(at.windows(2).all(|w| w[1] <= w[0] && w[0] - w[1] < 18.0), "{at:?}");
        let page = s.app.page(&f, s.app.scr());
        assert_eq!((keys(&s.app, &f).len(), says(&s.app, &f)[1].as_str(), at[0] - at.last().unwrap()), (1, CAME, 67.0 + 16.0));
        assert!(page.put.iter().all(|q| q.y >= 780.0 || q.y + q.h <= 800.0), "no line of it is cut");
        assert!(s.go(20).is_empty());
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
    }

    /// (The owner, 28 December: "search bar, leaderboard, plus button etc changes color on scroll and at the same time don't like that being sticky, it should just reappear when scrolling up".) A finger on the store's first page, and on a
    /// category's: the head goes with it and is away, comes with it as soon as it turns, wherever the page is, and stops when it is whole; let go half way it goes on to the nearer side. All of it as the loop runs it.
    #[test]
    fn the_head_goes_with_the_page_and_comes_back_when_one_scrolls_up() {
        let _look = violet::faceplate::look::hold_worn();
        fp::look::exchange(std::env::var_os("DARK").is_some());
        let (f, fonts) = (Typography::load(), Fonts::load());
        for (name, scr, high) in [("store", Scr::Main, FIELD + FIELD_H), ("looks", Scr::Cat(0), page::HEAD)] {
            let mut s = Stage::new(&f, &fonts, |a| {
                *a = shop("", &f);
                if scr != Scr::Main {
                    a.open(&f, scr);
                }
                for pic in a.index.items.iter().map(|i| i.picture.clone()).collect::<Vec<_>>() {
                    a.pics.insert(pic.clone(), ships::picture(&pic).unwrap());
                }
            });
            s.app.fit(&f);
            let shots = std::env::var_os("OSSTORE_SHOTS");
            let shot = std::cell::Cell::new(0);
            // one frame, with what a finger does in it
            let frame = |s: &mut Stage, touch: Option<(u16, f32)>| -> [f32; 2] {
                s.t += std::time::Duration::from_micros(16_667);
                violet::frame::stands_at(Some(s.t));
                if let Some((kind, y)) = touch {
                    s.app.touch(&f, kind, 300.0, y, violet::faceplate::scroll::stamp(0, s.t));
                }
                // (whether it still moves is asked of the clock on the wall, which has nothing to do with the time of these frames)
                if s.app.list_ref().moving() || s.app.list_ref().tracking() {
                    s.app.list().step(s.t);
                }
                s.app.heads(s.t);
                s.app.flow(s.t);
                s.cv = s.whole();
                if let Some(dir) = &shots {
                    crate::shot(&s.cv, std::path::Path::new(dir), &format!("head-{name}-{:03}", shot.replace(shot.get() + 1)));
                }
                [s.app.up(), s.app.list_ref().shown()]
            };
            // a finger that goes from y by dy, rests there, and is lifted
            let push = |s: &mut Stage, y: f32, dy: f32, frames: usize| -> Vec<[f32; 2]> {
                let mut all = vec![[s.app.up(), s.app.list_ref().shown()]];
                all.push(frame(s, Some((TOUCH_DOWN, y))));
                for k in 1..=frames {
                    all.push(frame(s, Some((TOUCH_MOVE, y + dy * k as f32 / frames as f32))));
                }
                (0..14).for_each(|_| all.push(frame(s, Some((TOUCH_MOVE, y + dy)))));
                all
            };
            // (from the search field too, which is a part of the page)
            let down = push(&mut s, if scr == Scr::Main { 122.0 } else { 400.0 }, -90.0, 10);
            assert!(s.app.pressed.is_none() && down.iter().all(|p| p[0] == p[1]), "{name}: with the page: {down:?}");
            assert!(down.last().unwrap()[0] > 70.0);
            let away = push(&mut s, 700.0, -500.0, 20);
            assert_eq!(away.last().unwrap()[0], high, "{name}: away: {away:?}");
            let turns = push(&mut s, 300.0, 60.0, 12);
            let far = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0] - (a[1] - b[1])).abs();
            assert!(turns.windows(2).filter(|w| w[0][0] < high).all(|w| far(w[0], w[1]) < 0.01) && far(turns[0], *turns.last().unwrap()) <= 4.5, "{name}: it comes as the page does: {turns:?}");
            let whole = push(&mut s, 300.0, 170.0, 20);
            let last = *whole.last().unwrap();
            assert!(last[0] == 0.0 && last[1] > 200.0, "{name}: whole, far down the page: {last:?}");
            assert_eq!(s.app.hit(&f, 34.0, 66.0).map(|h| h.0), Some(if scr == Scr::Main { Hit::Board } else { Hit::Back }));
            // half way, and let go
            for (dy, to) in [(-0.3 * high, 0.0), (-0.7 * high, high)] {
                let half = push(&mut s, 400.0, dy - 10.0, 12).last().unwrap()[0];
                assert!(half > 0.0 && half < high, "{name}: {half}");
                let mut way = vec![half, frame(&mut s, Some((TOUCH_UP, 400.0 + dy - 10.0)))[0]];
                let off = s.app.list_ref().shown();
                while s.app.heads_move() {
                    way.push(frame(&mut s, None)[0]);
                    assert!(way.len() < 50);
                }
                assert!(way.windows(2).all(|w| (w[1] - w[0]) * (to - half) >= 0.0) && *way.last().unwrap() == to && s.app.list_ref().shown() == off, "{name}: {way:?}");
            }
            assert!(!s.app.list_ref().moving() && s.app.rooms(&f).is_some_and(|r| r.is_empty()), "and nothing is drawn any more");
        }
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
    }

    /// The same while a finger pushes the line, slowly and as fast as one can: only where it was and where it is anything is drawn, and that is what the
    /// page drawn anew would be. Let go, it runs to its end and nothing is drawn any more.
    #[test]
    fn pushed_by_a_finger_the_line_leaves_nothing_behind() {
        let _look = violet::faceplate::look::hold_worn();
        let (f, fonts) = (Typography::load(), Fonts::load());
        for (step, end) in [(5.0f32, 208.0f32), (-5.0, -4.0), (70.0, 208.0), (-70.0, -4.0)] {
            let mut s = Stage::new(&f, &fonts, |a| *a = shop("Slim", &f));
            s.app.touch(&f, TOUCH_DOWN, 180.0, 300.0, 1_000);
            assert!(s.go(1).is_empty(), "a hand on it moves nothing");
            let (mut x, mut t) = (180.0f32, 1_000);
            while (40.0..320.0).contains(&(x + step)) {
                (x, t) = (x + step, t + 16_667);
                s.app.touch(&f, TOUCH_MOVE, x, 300.0, t);
                let wide = s.go(1).iter().map(|r| r.width()).max().unwrap_or(0);
                assert!(step.abs() > 60.0 || wide <= 468, "{wide}");
                assert!(s.cv.px[..] == s.whole().px[..], "{step} {x}");
            }
            s.app.touch(&f, TOUCH_UP, x, 300.0, t + 16_667);
            for _ in 0..70 {
                s.go(1);
                assert!(s.cv.px[..] == s.whole().px[..]);
            }
            assert!(s.go(20).is_empty());
            assert!(s.app.on_seam(&f, 78.0 + end.clamp(0.0, 204.0), 300.0) && !s.app.on_seam(&f, 180.0, 300.0), "{step}");
        }
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
    }

    /// What is only tried is not installed, and its page says until when it is there: it can stay, or go. Home does either.
    #[test]
    fn what_is_tried_is_not_installed_until_it_stays() {
        use violet::faceplate::look;
        let _look = look::hold_worn();
        let f = Typography::load();
        let mut app = shop("Slim", &f);
        app.still = true;
        assert_eq!(app.act(&f, Hit::Try), Some(Ask::Try("own.control/slim".into())), "no Mac is asked for");
        // Home put it on, and says so (violet::shop::worn)
        look::put_on("control", "slim");
        let form = |v: &str| Form::of("control", v).unwrap();
        app.tried = Some(Tried { form: form("slim"), before: form("hill"), name: "Slim".into(), sign: "pill".into() });
        assert!(!app.worn(&f, 200) && app.time.moments().len() == 1, "nothing for Time Machine");
        app.flow(violet::frame::time());
        assert_eq!(keys(&app, &f).iter().map(|k| k.0.as_str()).collect::<Vec<_>>(), ["Install", "Go back"]);
        assert_eq!(says(&app, &f)[1], "Until you lock the phone");
        assert!(app.seam().is_some_and(|(s, _)| s.there() && s.yours == "own.control/hill.png+"), "yours is what was there before");
        assert_eq!((app.act(&f, Hit::Do), app.act(&f, Hit::Try)), (Some(Ask::Ends(true)), Some(Ask::Ends(false))));
        // the other one of the same part: it is what the phone has, whatever is tried
        let hill = app.index.find("own.control/hill").unwrap().clone();
        assert!(app.on(&hill) && !app.trying(&hill));
        // something else for that part is put on: the try is over
        app.wear(&f, &[form("hill")], false, false);
        assert!(app.tried.is_none());
        // it stays
        look::put_on("control", "slim");
        assert!(app.worn(&f, 300));
        assert_eq!((app.installed.own().map(|c| c.name.clone()).collect::<Vec<_>>(), app.time.moments()[0].at), (vec!["Slim".to_string()], 300));
        look::wear(look::Settings::default());
    }

    /// Yours stands beside theirs where that says something: the same part of the phone, or Home as it is on this phone.
    #[test]
    fn yours_is_the_phone_as_it_is_now() {
        use violet::faceplate::look;
        let _look = look::hold_worn();
        let f = Typography::load();
        let mut app = shop("", &f);
        let made = |repo: &str, part: &str, more: u8| Item { repo: repo.into(), commit: "c".repeat(40), name: repo.into(), part: part.into(), picture: format!("https://x/{repo}/phone.png"), more, checked: true, ..Item::default() };
        app.index.items.extend([made("ann/paper", "look", 0), made("bo/keys", "keyboard", 0), made("cy/three", "look", 2)]);
        let beside = |a: &App, repo: &str| a.beside(a.index.find(repo).unwrap());
        assert_eq!((beside(&app, "icons/loop").as_deref(), beside(&app, "ann/paper").as_deref(), beside(&app, "own.violet/thumb").as_deref()), (Some("home"), Some("home"), Some("own.violet/side.png")));
        assert_eq!((beside(&app, "bo/keys"), beside(&app, "cy/three"), beside(&app, "own.control/hill")), (None, None, None), "its picture is not Home; a finger turns three pictures; it is on the phone");
        // with other icons on, Home as it is now has those; so it has for a look of somebody's
        app.wear(&f, &[ships::form("icons/crayon").unwrap()], false, false);
        app.wear(&f, &[ships::form("own.control/slim").unwrap()], false, false);
        assert_eq!((beside(&app, "icons/loop").as_deref(), beside(&app, "ann/paper").as_deref(), beside(&app, "icons/crayon")), (Some("icons/crayon.png"), Some("icons/crayon.png"), None));
        assert_eq!(beside(&app, "own.control/hill").as_deref(), Some("own.control/slim.png"));
        // a page of somebody's change has the phone every page has, its figures under it, and no Try
        app.open(&f, Scr::Item(app.index.items.iter().position(|i| i.repo == "ann/paper").unwrap() as u16));
        let page = app.page(&f, app.scr());
        let phone = page.put.iter().find(|q| matches!(q.el, El::Own(Own::Both(_)))).unwrap();
        assert_eq!([phone.x, phone.y, phone.w], [90.0, 4.0 + p::BELOW, 180.0]);
        let figures = page.put.iter().find(|q| matches!(q.el, El::Figures(_))).unwrap();
        assert!((figures.y - phone.y - phone.h - 28.0).abs() < 0.1 && !keys(&app, &f).iter().any(|k| k.2 == Some(Hit::Try)));
        look::wear(look::Settings::default());
    }

    /// The message that says that it is on now hangs 106 deep from the glass, as black as the phone's frame: there is white between the two. And at rest nothing is cut at the glass's foot.
    #[test]
    fn a_page_of_what_comes_with_the_phone_has_room_at_its_head_and_foot() {
        let _look = violet::faceplate::look::hold_worn();
        let f = Typography::load();
        for name in ["Hill", "Slim", "At your thumb", "Loop"] {
            let app = shop(name, &f);
            let page = app.page(&f, app.scr());
            let phone = page.put.iter().find(|q| matches!(q.el, El::Own(Own::Both(_)) | El::Phone { .. })).unwrap();
            assert!(phone.y - pics::body(phone.w) >= 106.0 + 8.0, "{name}: the phone begins at {}", phone.y);
            assert!(page.put.iter().all(|q| q.y >= 800.0 || q.y + q.h <= 800.0), "{name}: {:?}", page.put.iter().map(|q| (q.y, q.h)).collect::<Vec<_>>());
        }
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
    }

    /// The line never stands on what matters. Violet at the thumb sits in the middle of the glass, and the line stood there too: "I don't see the agent there" (the owner, 27 December). It waits at the
    /// left end, and all of her is seen.
    #[test]
    fn the_line_hides_nothing_of_what_matters() {
        let _look = violet::faceplate::look::hold_worn();
        let f = Typography::load();
        for (name, at) in [("Slim", 102.0), ("At your thumb", -4.0), ("Loop", 102.0)] {
            let mut app = shop(name, &f);
            app.still = true;
            // (as far as a finger can be to the right of it and have it)
            assert!(app.on_seam(&f, 78.0 + at + 27.9, 300.0) && !app.on_seam(&f, 78.0 + at + 28.1, 300.0), "{name}: not at {at}");
            assert!(keys(&app, &f).iter().any(|k| k.2 == Some(Hit::Try)), "{name}");
            assert_eq!(says(&app, &f)[1], "No restart needed", "{name}");
        }
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
    }

    /// Whoever swipes back once more than there are pages opens nothing: a finger that goes clearly across what stands on the first page presses nothing.
    #[test]
    fn a_finger_across_the_first_page_opens_nothing() {
        let _look = violet::faceplate::look::hold_worn();
        let f = Typography::load();
        let mut app = shop("", &f);
        app.still = true;
        let wide: Vec<f32> = app.page(&f, Scr::Main).put.iter().filter(|q| q.hit.is_some() && q.w > 250.0 && q.y < 700.0).map(|q| q.y + q.h / 2.0).collect();
        assert!(!wide.is_empty());
        for y in wide {
            app.touch(&f, TOUCH_DOWN, 90.0, y, 1_000);
            for k in 1..=10 {
                app.touch(&f, TOUCH_MOVE, 90.0 + 14.0 * k as f32, y + 0.4 * k as f32, 1_000 + 12_000 * k);
            }
            assert_eq!((app.touch(&f, TOUCH_UP, 230.0, y + 4.0, 140_000), app.scr()), (None, Scr::Main), "at {y}");
            app.list().set(0.0);
            app.touch(&f, TOUCH_DOWN, 90.0, y, 900_000);
            assert!(app.pressed.is_some(), "a finger on it at {y} presses it");
            app.cancel_touch();
        }
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
    }

    #[test]
    fn a_finger_pushes_the_line_only_where_it_is_and_the_page_from_everywhere() {
        let _look = violet::faceplate::look::hold_worn();
        let f = Typography::load();
        let mut app = shop("Slim", &f);
        app.still = true;
        let drag = |app: &mut App, from: [f32; 2], by: [f32; 2]| {
            app.touch(&f, TOUCH_DOWN, from[0], from[1], 1_000);
            for k in 1..=10 {
                app.touch(&f, TOUCH_MOVE, from[0] + by[0] * k as f32 / 10.0, from[1] + by[1] * k as f32 / 10.0, 1_000 + 60_000 * k);
            }
            app.touch(&f, TOUCH_UP, from[0] + by[0], from[1] + by[1], 900_000)
        };
        let at = |a: &App| (0..=204i32).find(|x| a.on_seam(&f, 78.0 + *x as f32 + 27.5, 300.0) && !a.on_seam(&f, 78.0 + *x as f32 + 28.5, 300.0)).unwrap_or(-1);
        assert_eq!(at(&app), 102);
        // sideways it goes along, from where it was clear that the finger goes sideways, so without a jump; from beside it nothing does (there a finger
        // to the right is the way back: turns.rs)
        assert!(drag(&mut app, [170.0, 400.0], [-60.0, 6.0]).is_none());
        assert_eq!(at(&app), 52);
        drag(&mut app, [260.0, 400.0], [-60.0, 0.0]);
        assert_eq!(at(&app), 52);
        // up and down the page goes, from the line as from anywhere
        assert!(app.list_ref().offset() == 0.0);
        drag(&mut app, [128.0, 500.0], [3.0, -120.0]);
        assert!(app.list_ref().offset() > 90.0 && at(&app) == 52, "{}", app.list_ref().offset());
        app.list().set(0.0);
        // a touch on the phone fills the screen with what was touched, and one on the line does nothing
        for (x, pic) in [(90.0, Some("own.control/hill.png+")), (250.0, Some("own.control/slim.png+")), (130.0, None)] {
            app.touch(&f, TOUCH_DOWN, x, 300.0, 1_000);
            let ask = app.touch(&f, TOUCH_UP, x, 300.0, 40_000);
            assert_eq!(ask, pic.map(|_| Ask::Open(Scr::Full)), "{x}");
            if let Some(pic) = pic {
                app.open(&f, Scr::Full);
                assert_eq!(app.full_picture().as_deref(), Some(pic));
                app.stack.pop();
            }
        }
        // near the line the phone does not give in as a key does: that is a hand on the line
        app.touch(&f, TOUCH_DOWN, 130.0, 300.0, 1_000);
        assert!(app.pressed.is_none());
        app.touch(&f, TOUCH_UP, 130.0, 300.0, 40_000);
        // at its left end it can be taken from beside the phone as well; the key back over it stays that key
        app.line_at(-4.0);
        assert!(app.on_seam(&f, 55.0, 300.0) && !app.on_seam(&f, 55.0, 58.0));
    }

    #[test]
    fn another_application_leads_to_a_page_of_the_store() {
        let _look = violet::faceplate::look::hold_worn();
        let f = Typography::load();
        let mut app = App::new(Index::default(), Installed::default());
        app.time = crate::time::tests::some();
        // (Snow and Night are on it: nothing is missing)
        app.installed.id = "x".into();
        for (to, scr, chosen) in [("time\n", Scr::Time, 0), ("time/2", Scr::Time, 2), ("time/99", Scr::Time, 3), ("installed", Scr::Had, 0)] {
            app.led(&f, to);
            assert_eq!((app.scr(), app.time.chosen()), (scr, chosen), "{to}");
        }
    }

    #[test]
    fn a_newer_one_is_offered_where_it_is_installed_and_put_in_its_place() {
        let _look = violet::faceplate::look::hold_worn();
        let f = Typography::load();
        let (old, new) = ("a".repeat(40), "b".repeat(40));
        let has = Installed::parse(&format!(r#"{{"violet":1,"id":"x","changes":[{{"repo":"ann/violet-snow","commit":"{old}","name":"Snowfall","line":"It snows","part":"home"}}]}}"#));
        let mut app = App::new(Index::default(), has);
        app.paired = true;
        app.time.learn(&app.installed, 100, 100);
        app.open(&f, Scr::Had);
        let item = |commit: &str| Item { repo: "Ann/violet-snow".into(), commit: commit.into(), name: "Snowfall".into(), part: "home".into(), checked: true, ..Item::default() };
        let row = |a: &App| {
            a.page(&f, Scr::Had).put.into_iter().find_map(|p| match p.el {
                El::Row { second, trail: Trail::Pill(word, hit), .. } => Some((word, second, hit)),
                _ => None,
            })
        };
        app.learn(Index { items: vec![item(&old)], ..Index::default() });
        assert_eq!(row(&app).map(|r| (r.0, r.2)), Some(("Remove", Hit::Remove(0))));
        app.learn(Index { items: vec![item(&new)], ..Index::default() });
        let (word, second, hit) = row(&app).unwrap();
        assert_eq!((word, second.as_str()), ("Update", "There is a new one"));
        match app.act(&f, hit) {
            Some(Ask::Build { how: "update", list, .. }) => assert_eq!(list.iter().map(|r| r.commit.clone()).collect::<Vec<_>>(), [new], "the new one, in the place of the old"),
            _ => panic!("not an update"),
        }
        // taken off, it is there until the restart, and between its tap and the restart nothing else can be asked for
        app.job = Job { state: State::Restart, how: "remove".into(), about: "ann/violet-snow".into(), ..Job::default() };
        let words = |a: &App| {
            let of = |el: El| match el {
                El::Row { second, trail: Trail::None, .. } => Some(second),
                El::Key { says, .. } => Some(says.word),
                El::Arrival(arrival, _) => Some(arrival.says().word.clone()),
                _ => None,
            };
            a.page(&f, Scr::Had).put.into_iter().filter_map(|p| of(p.el)).collect::<Vec<_>>()
        };
        assert_eq!(words(&app), ["Gone after the restart", "Restart"]);
        assert!(matches!(app.act(&f, Hit::Done), Some(Ask::Restart)));
        app.job.state = State::Leaving;
        assert_eq!(words(&app), ["Gone after the restart", "Restarting"]);
        assert!(app.act(&f, Hit::Done).is_none() && app.act(&f, Hit::Remove(0)).is_none());
        // (GitHub knows a name in any case; the system writes it small)
        app.job = Job { state: State::Working, how: "update".into(), about: "Ann/Violet-Snow".into(), ..Job::default() };
        assert!(row(&app).is_none(), "on its way: no key in its row");
        app.job.state = State::Restart;
        assert_eq!(words(&app), ["Updated after the restart", "Restart"]);
    }

    /// Its frames for so long; SELECT_SHOTS=DIR writes the last one as `name`.
    fn goes(app: &mut App, f: &Typography, fonts: &Fonts, ms: u64, name: &str) {
        let (end, mut cv) = (Instant::now() + std::time::Duration::from_millis(ms), Canvas::new(violet::W, violet::H));
        while Instant::now() < end {
            app.edit.advance(violet::frame::time());
            if let Some((field, text, keys)) = app.written() {
                field.step(text, keys);
            }
            app.draw(&mut cv, f, fonts);
            std::thread::sleep(std::time::Duration::from_millis(8));
        }
        if let Ok(dir) = std::env::var("SELECT_SHOTS") {
            let mut out = format!("P6 {} {} 255\n", cv.w, cv.h).into_bytes();
            out.extend(cv.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
            std::fs::write(format!("{dir}/{name}.ppm"), out).unwrap();
        }
    }
    fn touched(app: &mut App, f: &Typography, x: f32, y: f32) -> Option<Ask> {
        assert!(app.touch(f, TOUCH_DOWN, x, y, 1_000).is_none());
        app.touch(f, TOUCH_UP, x, y, 2_000)
    }

    /// The owner, 28 December: "for closing the keyboard the animation is feeling rigid and not smooth" (canvas 907). The page makes room for the keyboard and has its place again with it,
    /// on its movement: in every picture it has done as much of its way as that.
    #[test]
    fn the_page_one_writes_on_goes_with_the_keyboard() {
        let _look = violet::faceplate::look::hold_worn();
        let f = Typography::load();
        let mut app = yours();
        app.act(&f, Hit::Edit);
        app.open(&f, Scr::Edit);
        app.fit(&f);
        let most = app.page(&f, Scr::Edit).max();
        app.list().set(most);
        let mut now = violet::frame::time();
        violet::frame::stands_at(Some(now));
        // (as main.rs has it)
        let mut goes = |app: &mut App, pictures: usize, each: &mut dyn FnMut(&App, f32, f32)| {
            for _ in 0..pictures {
                now += std::time::Duration::from_micros(16_667);
                violet::frame::stands_at(Some(now));
                app.edit.advance(now);
                if let Some(off) = app.edit.went.take() {
                    app.list().set(off);
                    app.fit(&f);
                }
                each(app, app.edit.keyboard.as_ref().map_or(0.0, violet::keyboard::Keyboard::up), app.list_ref().offset());
            }
        };
        let Some(Ask::Glide(to)) = app.act(&f, Hit::Field(crate::edit::TEXT)) else { panic!("it goes somewhere") };
        app.fit(&f);
        assert!(app.edit.rides(most, to) && to > most + 20.0, "{most} {to}");
        let mut with = |app: &App, up: f32, off: f32| assert!((off - (most + (to - most) * up)).abs() < 0.1, "{off} of {most} to {to} at {up}, {}", app.edit.typing());
        goes(&mut app, 50, &mut with);
        assert_eq!(app.list_ref().offset(), to);
        app.edit.open(None);
        app.fit(&f);
        goes(&mut app, 60, &mut with);
        assert!(app.edit.keyboard.is_none() && (app.list_ref().offset() - most).abs() < 0.01);
        violet::frame::stands_at(None);
    }

    /// What one writes about something one made is taken as any other text, over its lines, and never gets longer than it may be.
    #[test]
    fn a_description_can_be_taken_and_typed_over() {
        use violet::{keyboard::Key, select::Word};
        let _look = violet::faceplate::look::hold_worn();
        let (f, fonts) = (Typography::load(), Fonts::faceplate());
        violet::clip::own(&"softly ".repeat(80));
        let mut app = yours();
        app.act(&f, Hit::Edit);
        app.open(&f, Scr::Edit);
        app.edit.sheet.text = "Snow falls behind your tiles, slowly. It rests when the phone does, and goes on in the evening.".into();
        app.act(&f, Hit::Field(crate::edit::TEXT));
        app.fit(&f);
        let to = app.edit.reach(&f, 0.0);
        app.list().set(to);
        let runs = |app: &mut App, ms: u64| goes(app, &f, &fonts, ms, "osstore-edit");
        runs(&mut app, 700);
        // where a word of it stands on the glass
        let at = |app: &App, word: &str| {
            let page = app.page(&f, Scr::Edit);
            let (put, lines) = page.put.iter().find_map(|q| if let El::Box(_, lines, true) = &q.el { Some((q, lines)) } else { None }).unwrap();
            let n = lines.iter().position(|l| l.contains(word)).unwrap();
            (put.x + 20.0 + f.width(p::body(), &lines[n][..lines[n].find(word).unwrap()]) + 6.0, put.y - app.list_ref().shown() + 46.0 + 20.0 * n as f32)
        };
        let twice = |app: &mut App, word: &str| {
            let (x, y) = at(app, word);
            for _ in 0..2 {
                assert!(touched(app, &f, x, y).is_none());
                runs(app, 40);
            }
            runs(app, 400);
        };
        twice(&mut app, "evening");
        assert_eq!(app.edit.field.taken(app.edit.context()), "evening");
        "morning".chars().for_each(|c| app.edit.key(Key::Typed(c)));
        assert!(app.edit.sheet.text.ends_with("goes on in the morning."));
        runs(&mut app, 20);
        twice(&mut app, "tiles");
        app.edit.key(Key::Back);
        assert!(app.edit.sheet.text.starts_with("Snow falls behind your, slowly."), "{}", app.edit.sheet.text);
        // more than there is room for is put in as far as it goes; then no key adds a letter
        runs(&mut app, 20);
        twice(&mut app, "slowly");
        let (x, y) = app.edit.field.word_at(Word::Paste).unwrap();
        touched(&mut app, &f, x, y);
        assert_eq!((app.edit.sheet.text.chars().count(), app.edit.on), (400, Some(crate::edit::TEXT)));
        app.edit.key(Key::Typed('x'));
        assert_eq!(app.edit.sheet.text.chars().count(), 400);
        app.edit.key(Key::Back);
        assert_eq!(app.edit.sheet.text.chars().count(), 399);
        // from one field to the next nothing stays taken
        app.act(&f, Hit::Field(crate::edit::NAME));
        assert!(!app.edit.field.any());
    }

    /// The words one looks for are taken as any others. (SELECT_SHOTS=DIR writes what it looks like.)
    #[test]
    fn what_one_looks_for_can_be_taken_and_typed_over() {
        use violet::{keyboard::Key, select::Word};
        let _look = violet::faceplate::look::hold_worn();
        let (f, fonts) = (Typography::load(), Fonts::faceplate());
        violet::clip::own("bright");
        let mut app = App::new(Index::default(), Installed::default());
        app.open(&f, Scr::Search);
        for c in "dark nights".chars() {
            app.field.press(&mut app.keyboard, Key::Typed(c), &mut app.typed, 40);
        }
        let runs = |app: &mut App, ms: u64| goes(app, &f, &fonts, ms, "osstore-taken");
        let tap = |app: &mut App, x: f32, y: f32| touched(app, &f, x, y);
        runs(&mut app, 20);
        let line = p::FIELD_Y + FIELD_H / 2.0;
        for _ in 0..2 {
            tap(&mut app, X + 56.0, line);
            runs(&mut app, 40);
        }
        runs(&mut app, 400);
        assert_eq!(app.field.taken(&app.typed), "dark");
        let paste = app.field.word_at(Word::Paste).expect("it can be put in");
        tap(&mut app, paste.0, paste.1);
        assert_eq!((app.typed.as_str(), app.scr()), ("bright nights", Scr::Search));
        app.field.press(&mut app.keyboard, Key::Typed('!'), &mut app.typed, 40);
        assert_eq!(app.typed, "bright! nights", "one writes where the caret is");
        // the cross still empties it
        runs(&mut app, 20);
        tap(&mut app, TX + TW - FIELD_H / 2.0, line);
        assert_eq!(app.typed, "");
    }
}
