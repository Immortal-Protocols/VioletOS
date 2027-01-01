//! The App Store in Studio, the OS Store's sibling (the owner's canvas: companion/mac/taste/os-store, version 11, "App Store" and
//! "My apps"; the same parts: violet::shop). The first page: whole phones two in a row, a category for each page, side by side
//! under a finger (strip.rs); at the foot stands one bar, the search and the four words (bar.rs). Behind the phone key: what is installed,
//! what its owner made, and the leaderboard. An application has one page, whoever made it (own.rs), and its versions one of their own.
//! This file is what stands on the pages and what a touch does; how they are drawn and move is show.rs. What a key does in the end is the Store's own (main.rs `Store`): fetching a release, installing, updating,
//! taking off, asking the Agent.
use crate::board::Person;
use crate::catalogue::Entry;
use crate::github::InstallStage;
use crate::looks::{self, About, Got, Looks};
use crate::made::{self, Clock, Copy, Kept, Why};
use crate::shelf::{self, App, KINDS};
use crate::{board, pic, Store};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};
use violet::{
    device::{TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP},
    faceplate::{self as fp, ask::{self, Ask as Question, Said}, scroll::Scroller, spring::{Motion, Tracker}, studio as st, tokens::gesture, touch::Touch, Typography},
    keyboard::{self, Key, Keyboard},
    shop::{
        arrival::{Arrival, Goal},
        bar::{self, Bar, Part, Words},
        find::{Find, SAYS_NONE},
        page::{self, Card},
        parts::{self as p, Says, SOFT, TW, TX, W, X},
        pics::{self, Picture},
        product::From,
        selector::{self, Selector},
        sift::Sift,
        stars::{self, Stars},
        strip::Strip,
        turn::Origin,
        versions::Opens,
    },
    select::{Did, Field},
    top::{self, Say},
};

/// What is said of one application, and what one made oneself.
#[path = "own.rs"]
pub mod own;
/// An app by its link.
#[path = "link.rs"]
pub mod link;

/// How much of the glass a first page has: all of it, since nothing stands at its foot any more.
const VIEW: f32 = 800.0;
/// Where a page's first phones or words begin, under its name.
const TOP: f32 = 104.0;
/// A finger may be so far over the bar and still means a word in it.
const OFF_BAR: f32 = 28.0;
/// How far under its last row a page goes on; and a first page, so that it comes to stand clear of the bar at the foot.
const REST: f32 = 40.0;
const OVER_BAR: f32 = VIEW - bar::TOP + bar::CLEAR_OF_IT;
/// What lies behind the phone key, as the bar says it; and how wide the kinds are in it (a test holds them to the typeface).
const SIDES: [&str; 2] = ["My apps", "Leaderboard"];
const KINDS_W: [f32; 4] = [48.7, 38.5, 42.8, 38.9];
/// All that stands at the head of the first pages ends here, its name and its round keys: so far down nothing of it is to be seen. What follows begins under it.
pub const LOW: f32 = st::HEAD_END;
const FIRST: f32 = st::BELOW;
/// So far under the bar's upper edge nothing of a page is seen.
pub const HIDES: f32 = 16.0;
/// So many pictures are asked for before anybody sees them, those on the page among them.
const AHEAD: usize = 26;
/// What was found begins where the name and the round keys stand, which give way to it: so one row of it with its names is free over the bar on the keyboard.
const FOUND: f32 = st::HEAD_TOP;
/// How far under the upper edge of its line the one large figure of a page begins (a test holds it to the typeface).
const OVER_FIGURE: f32 = 8.0;
/// A row of one line (as a slider's box).
pub const LINE_H: f32 = st::LINE_H;
/// The key that has Violet make one.
const MAKE: &str = "Make a new app";
/// A finger pushes the page to the side only where it goes so much further across than up or down: a thumb goes up in a bow, and the page went to the side with it instead of up.
const ACROSS: f32 = 1.6;
/// A pull that begins so near to the screen's side is not this page's: Back at the left, Violet at the right.
const SIDE: f32 = 24.0;

/// What a touch can press. An application and a person by a number (`Front::no`), which stays theirs while the lists change.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    Back,
    Plus,
    /// The key at the top left: what is on this phone.
    Phone,
    /// The search: its glass, and the cross that ends it.
    Glass,
    Cross,
    /// An application's page.
    App(u16),
    /// The first page again.
    Shop,
    /// The page's one key: get it, open it, or have it built; or have the newest version of it.
    Do,
    ReleaseChoice,
    Update,
    /// The same at the end of its row in My apps.
    Start(u16),
    Renew(u16),
    Delete(u16),
    Mod,
    Full,
    /// The star, given or taken back.
    Star,
    Forks,
    /// The round key on its page: the rest of what one does with it.
    Rest,
    /// Its versions, from here or there on its page; there a row that opens or closes, and the key in one.
    Versions(From),
    Row(u8),
    Take(u8),
    Person(u16),
    /// Put what one made into the store.
    Add(u16),
    /// Its address on GitHub, to be pasted somewhere else.
    Link(u16),
    Make,
    /// An app by its link on GitHub (link.rs): the field for it, the one that was copied, nothing in it again, and get it.
    Address,
    Paste,
    Empty,
    Go,
    Retry,
}

/// A page. The first five are the ones the store begins with: a category, what the search found, and what lies behind the phone key.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Scr {
    Kind(u8),
    Found,
    My,
    Board,
    App(u16),
    Versions(u16),
    Full,
    Add,
    Person(u16),
}

/// What only this store draws.
pub enum Own {
    /// A person's face, large.
    Face(String),
    /// A place of the leaderboard, and whether it is the owner's.
    Board(usize, bool),
    /// One that its owner made.
    Mine(own::Mine),
    /// The same by its sign alone, free on the row, and its name.
    Signed { sign: String, name: String, end: f32 },
    /// The word at the end of such a row.
    Pill(&'static str),
    /// The same as the one thing to do here: black, as every such key.
    Black(&'static str),
    /// The field for a link, and how much room what stands at its end takes; and the sign that empties it.
    Write { end: f32 },
    Empties,
    /// What comes out from under that field: so far down in it the field ends, and nothing of it is seen over that.
    Under(f32, Box<Own>),
    /// The app a link leads to, how much of it is there, and what is missing in a link.
    Found(link::Found),
    Share(f32),
    Says(&'static str),
    /// A row that closes: so much of it has gone into the page.
    Gone(f32),
}
pub type El = page::El<Hit, Own>;
pub type Trail = page::Trail<Hit>;
pub type Page = page::Page<Hit, Own>;

pub struct Over {
    pub scr: Scr,
    pub scroll: Scroller,
    /// What was touched on the page under it: it came out of that, and goes back into it.
    pub by: Option<Hit>,
}

/// What a finger that is down took hold of.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
enum Hold {
    /// Nothing yet: it may become a tap, a scroll, or a push to the side.
    #[default]
    Open,
    List,
    /// The page, to the side.
    Side,
    /// The white shape in the bar: it came down on that, so far from its middle, or beside it.
    White { took: bool, from: f32 },
    /// The bar: the search, or a word there.
    Bar(Part),
}

#[derive(Default)]
struct Down {
    at: (f32, f32),
    hold: Hold,
    /// It came down on what scrolls, and where a push to the side is the page's own.
    in_list: bool,
    may_push: bool,
    moved: bool,
    trail: Tracker,
    /// The key it came down on, and where that is on the screen: as long as the finger is near it the key is pressed.
    key: Option<(Hit, [f32; 4])>,
}

/// What a touch asks of the page's movement (show.rs).
#[derive(Debug, PartialEq)]
pub enum Ask {
    /// This page, out of what was touched.
    Open(Scr, Hit),
    Close,
    /// Behind the phone key, or back from there.
    Behind(bool),
    /// The list goes there.
    Glide(f32),
}

pub struct Front<'a> {
    pub store: &'a mut Store,
    pub apps: Vec<App>,
    keys: RefCell<Vec<String>>,
    names: RefCell<Vec<String>>,
    /// The four categories of the first page, and which applications stand in each, in their order.
    pub shop: Strip,
    pub order: [Vec<String>; 4],
    /// Behind the phone key: My apps, and the leaderboard. Whether that is in front.
    pub phone: Strip,
    pub behind: bool,
    pub find: Find,
    pub stack: Vec<Over>,
    /// What was found stands there, or did in the last picture; and what goes for it, and comes (violet's shop/sift.rs).
    finds: bool,
    pub sift: Sift<Hit, Own>,
    /// The words in the bar: the kinds, and the two behind the phone key.
    pub(super) words: [Words; 2],
    /// The white shape among either: it goes with the pages, and with a finger in the bar.
    pub white: [Selector; 2],
    /// The finger that has it pulls the pages along, so many points behind it (what it took to know that is taken out).
    pushes: Option<f32>,
    pub stars: Stars,
    /// What the Agent's counter said last, and when it was asked.
    news: (Option<u64>, Instant),
    pub pressed: Option<Hit>,
    /// The rows a finger is on or has just left; the keys, which grow under it and swing back. `quiet`: the touch that came last did
    /// nothing else on the page.
    pub fading: fp::parts::Fading<Hit>,
    pub press: Touch<Hit>,
    pub quiet: bool,
    down: Option<Down>,
    pub(super) looks: Looks,
    looked: Option<(Scr, i32, String)>,
    pub pics: HashMap<String, Picture>,
    /// Those of which no picture was found: their sign stands for them.
    pub none: HashSet<String>,
    pub about: HashMap<String, About>,
    pub signed_figures: HashMap<String, made::Figures>,
    /// The address that is typed.
    pub link: String,
    pub link_keys: Keyboard,
    pub link_field: Field,
    /// One writes there: its keyboard is up, or comes. And how much room there is under the field (points), or how far that is on its way.
    pub links: bool,
    pub link_room: Motion,
    /// What stood there when it was emptied: what that led to goes back behind the field.
    link_left: String,
    pub faces: pic::Faces,
    /// Whose faces these are.
    faced: Vec<String>,
    pub people: Vec<Person>,
    pub me: String,
    pub clock: Clock,
    /// What GitHub says of what its owner made; why it says nothing newer, for all of them and for one; which one it is asked for
    /// now, when each was asked for last, and how many questions it still answers this hour.
    pub kept: Kept,
    pub copies: HashMap<String, Copy>,
    /// What the phone was told last of whose the apps here are (`tells_whose`).
    told_mine: Option<Vec<(String, String)>>,
    told_known: Option<String>,
    /// Another version of an application is wanted, by its number ("ui.store": `leads`): the list of its versions is on its way. And of which one it
    /// was brought, on whose page one still is: that one is opened now, not brought up to date again.
    pub wants: Option<(String, String)>,
    brought: Option<String>,
    pub why: Option<Why>,
    pub gone: HashMap<String, Why>,
    pub asking: Option<String>,
    asked: Instant,
    pub tried: HashMap<String, Instant>,
    left: Option<u32>,
    /// Which version was asked for last on the page of those (its application, its number).
    bringing: Option<(String, String)>,
    /// Which row of that page is open.
    pub opens: Opens,
    /// The link that was copied somewhere else, when the page for a new one was opened, or the store was seen again.
    pub pasted: Option<String>,
    /// When the store came up: its signs draw themselves then, once.
    pub since: Instant,
    pub still: bool,
    /// Counts up with everything that changes on a page, and the moment the last frame was drawn for.
    pub version: u32,
    pub now: Instant,
    /// The one key of the page of each application that was open, and how its picture over that is seen (shop/arrival.rs); since when each
    /// is being installed; and what went wrong last: with which of them, in a few words, and when.
    arrivals: HashMap<String, Arrival>,
    lands: HashMap<String, Instant>,
    wrong: Option<(String, &'static str, Instant)>,
    /// The question before an application is deleted: which one, and the box (violet::faceplate::ask). Then the row it had closes. Or that box holds the
    /// rest of what one does with one's own: what each row does, and what is to be done once the box is away.
    pub question: Option<(String, Question)>,
    rest: Vec<Hit>,
    pub then: Option<Hit>,
    pub closes: Option<Closes>,
    /// When the top edge was asked last whether somebody wants what was deleted back.
    asked_back: Instant,
}

/// The row of an application that is not on the phone any more, `at` this place of the list, on its way out (0 to 1).
pub struct Closes {
    pub at: usize,
    pub sign: String,
    pub first: String,
    pub second: String,
    pub gone: Motion,
}
/// What went wrong stands on the key so long, then it is what it was.
const WRONG: Duration = Duration::from_millis(2600);
/// Installing is said when it takes longer than this; mostly it does not.
const LANDS: Duration = Duration::from_millis(700);

/// By then every sign has drawn itself.
pub const SIGNS: Duration = Duration::from_millis(1100);
/// "Copied" stands there so long.

/// What to write so that the shared settings, which said `said`, know exactly these as made by oneself, each with its sign.
pub fn told_whose(said: &str, mine: &[(String, String)]) -> Vec<String> {
    let had: Vec<(&str, &str)> = said.lines().filter_map(|l| l.trim().strip_prefix("fp.mine.")?.split_once('=')).map(|(id, v)| (id, v.trim())).filter(|(_, v)| !matches!(*v, "" | "-")).collect();
    let word = |w: &str| !w.is_empty() && !w.contains([' ', '=']);
    let new = mine.iter().filter(|(id, sign)| word(id) && word(sign) && !had.contains(&(id, sign))).map(|(id, sign)| format!("set fp.mine.{id} {sign}"));
    let gone = had.iter().filter(|h| !mine.iter().any(|m| m.0 == h.0)).map(|h| format!("set fp.mine.{} -", h.0));
    new.chain(gone).collect()
}

impl<'a> Front<'a> {
    pub fn new(store: &'a mut Store) -> Front<'a> {
        let mut front = Front {
            store,
            apps: Vec::new(),
            keys: RefCell::default(),
            names: RefCell::default(),
            shop: Strip::new(KINDS.len(), VIEW),
            order: Default::default(),
            phone: Strip::new(SIDES.len(), VIEW),
            behind: false,
            find: Find::new(VIEW),
            stack: Vec::new(),
            finds: false,
            sift: Sift::default(),
            words: [Words::of(&std::array::from_fn::<_, { KINDS.len() }, _>(|n| (KINDS[n].0, KINDS_W[n])), bar::FROM), Words::halves(SIDES)],
            white: [Selector::of_pages(), Selector::of_pages()],
            pushes: None,
            stars: Stars::load(&looks::kept("stars").unwrap_or_default()),
            news: (None, Instant::now()),
            pressed: None,
            fading: Default::default(),
            press: Touch::default(),
            quiet: false,
            down: None,
            looks: Looks::start(),
            looked: None,
            pics: HashMap::new(),
            none: HashSet::new(),
            about: HashMap::new(),
            signed_figures: HashMap::new(),
            link: String::new(),
            link_keys: Keyboard::with_action("done").without_emoji().without_words().leading().travels(keyboard::FOOT_WAY),
            link_field: Field::new(120),
            links: false,
            link_room: Motion::at(0.0),
            link_left: String::new(),
            faces: pic::Faces::new(std::iter::empty::<&str>()),
            faced: Vec::new(),
            people: looks::kept("board").and_then(|f| std::fs::read_to_string(f).ok()).and_then(|t| board::parse(&t)).unwrap_or_else(board::first),
            me: String::new(),
            clock: Clock::read(),
            kept: Kept::load(looks::kept("made")),
            copies: HashMap::new(),
            told_mine: None,
            told_known: None,
            wants: None,
            brought: None,
            why: None,
            gone: HashMap::new(),
            asking: None,
            asked: Instant::now(),
            tried: HashMap::new(),
            left: None,
            bringing: None,
            opens: Opens::default(),
            pasted: None,
            since: Instant::now(),
            still: false,
            version: 0,
            now: violet::frame::time(),
            arrivals: HashMap::new(),
            lands: HashMap::new(),
            wrong: None,
            question: None,
            rest: Vec::new(),
            then: None,
            closes: None,
            asked_back: Instant::now(),
        };
        // (Games the first time, then the category that was open last)
        let last = looks::kept("kind").and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
        front.shop.put(KINDS.iter().position(|k| k.0 == last.trim()).unwrap_or(0));
        front.learn();
        front
    }

    /// Something on a page is not what it was: whoever keeps a picture of one draws it again (show.rs).
    pub fn changed(&mut self) {
        self.version = self.version.wrapping_add(1);
    }
    /// Something moves: the signs do not go on drawing themselves where it comes to rest.
    pub fn signs_stand(&mut self) {
        if self.since.elapsed() < SIGNS {
            self.since = self.since.checked_sub(SIGNS).unwrap_or(self.since);
        }
    }
    /// This moment, as the frames count it.
    pub fn time(&self) -> Instant {
        self.now.max(violet::frame::time())
    }

    /// What is on the phone or on GitHub changed.
    pub fn learn(&mut self) {
        self.changed();
        self.me.clone_from(&self.store.me);
        self.still = fp::look().settings.is("reduce", "on");
        let came = |id: &str| self.store.receipts.get(id).map(|r| r.as_ref().map(|r| r.repo.clone()).unwrap_or_default());
        self.apps = shelf::all(&self.store.entries, &self.store.remote, &self.me, &came);
        self.known();
        self.stock();
        // what is gone has no page
        if let Some(gone) = self.stack.iter().position(|o| matches!(o.scr, Scr::App(n) | Scr::Versions(n) if self.app(n).is_none())) {
            self.stack.truncate(gone);
            self.lets_go();
        }
        let (repos, ids): (Vec<String>, Vec<String>) = self.followed().into_iter().map(|a| (a.repo.clone(), a.id.clone())).unzip();
        let now = violet::time::now_utc();
        // (as long as the list is not there yet, nobody knows what is gone from it)
        if !self.store.remote.is_empty() {
            self.kept.only(&repos, &ids, now);
        }
        // Rebuild from the verified snapshot, never an old response for the same repository name.
        self.signed_figures.clear();
        let mut followed = Vec::new();
        for a in self.apps.iter().filter(|a| a.indexed) {
            let Some(preview) = self.store.entries.iter().find(|e| e.key == a.key).and_then(|e| e.preview.as_ref()) else { continue };
            let figures = preview.figures();
            if self.follows(a) {
                followed.push((a.key.clone(), preview.source(), figures));
            } else {
                self.signed_figures.insert(a.key.clone(), figures);
            }
        }
        self.kept.samples(followed.iter_mut().map(|(_, source, f)| (source.clone(), f)), &self.clock);
        self.signed_figures.extend(followed.into_iter().map(|(key, _, f)| (key, f)));
        // since when the phone has the build it has of each, and what the store installed under its name
        let here: Vec<(String, String, u64)> = self.followed().into_iter().filter(|a| a.here).filter_map(|a| Some((a.id.clone(), a.repo.clone(), a.size?))).collect();
        self.copies.clear();
        for (id, repo, bytes) in here {
            let receipt = self.store.receipts.get(&id).and_then(Option::as_ref).filter(|r| r.repo.eq_ignore_ascii_case(&repo)).map(|r| (r.version.clone(), r.bytes));
            self.copies.insert(id.clone(), Copy { bytes, since: self.kept.build(&id, bytes, now), receipt });
        }
        self.tells_whose();
    }

    /// Which of the apps here one made oneself, and their signs, said to the phone (`fp.mine.ID`, one each: a value of the shared settings has 64 letters at
    /// most). My Violet lists them, and of an app that came before the phone kept a diary, or was taken from the store again, only the
    /// store knows it. Which of them are on GitHub (`fp.mine.ID.open`), and what that says of those that are there, goes with it (`.out`, `.by`): My Violet has no network. And which version
    /// the phone has (`.is`). (Of so many of them, the newest first: all the shared settings together have 16 KB.)
    pub fn whose(&self) -> Vec<(String, String)> {
        const FIGURES: usize = 12;
        let mut mine: Vec<(String, String)> = Vec::new();
        for a in shelf::made(&self.apps, &self.me).into_iter().filter(|a| a.here && a.removable) {
            mine.push((a.id.clone(), self.sign(a)));
            // (it is open to everybody already: Home does not offer that for it, home/src/hold.rs)
            if !a.own && !a.repo.is_empty() {
                mine.push((format!("{}.open", a.id), "yes".into()));
            }
            let room = mine.iter().filter(|m| m.0.ends_with(".out")).count() < FIGURES;
            let figures = self.figures(a).filter(|_| room && !a.own && !a.repo.is_empty());
            if let Some([out, by]) = figures.and_then(|f| f.told(self.stars.count(&a.repo, a.stars), a.forks)) {
                mine.extend([(format!("{}.out", a.id), out), (format!("{}.by", a.id), by)]);
            }
            if let Some(is) = self.copies.get(&a.id).filter(|_| room && !a.own).and_then(|c| made::which(c, self.figures(a), a.pushed)) {
                mine.push((format!("{}.is", a.id), is));
            }
        }
        mine
    }
    fn tells_whose(&mut self) {
        let mine = self.whose();
        self.tells_known();
        if self.told_mine.as_ref() == Some(&mine) {
            return;
        }
        // (one that was not taken is said again when the apps are read next)
        if told_whose(&violet::top::all("get-prefix fp.mine."), &mine).iter().all(|line| violet::sys(line).trim() == "ok") {
            self.told_mine = Some(mine);
        }
    }

    /// And what came out of what is here and in the store, whoever made it: My Violet shows every version of it, and says when there is a newer one.
    fn tells_known(&mut self) {
        let Some(file) = looks::shared() else { return };
        let here: Vec<(&App, Option<String>)> = self.followed().into_iter().filter(|a| a.here && a.removable && !a.own).map(|a| (a, (!self.mine(a)).then(|| self.is(a).unwrap_or_default()))).collect();
        let told: Vec<made::Told> = here.iter().filter_map(|(a, is)| Some(made::Told { id: &a.id, since: &a.since, line: &a.line, text: &a.text, is: is.as_deref(), figures: self.figures(a)? })).collect();
        let known = made::known(&told, self.clock.day(violet::time::now_utc()));
        if self.told_known.as_ref() != Some(&known) {
            violet::shop::apart::write(file, known.clone());
            self.told_known = Some(known);
        }
    }

    /// Everybody a page may show has a face.
    fn known(&mut self) {
        let mut names: Vec<&str> = self.apps.iter().map(|a| a.by.as_str()).chain(self.people.iter().map(|p| p.name.as_str())).filter(|n| !n.is_empty()).collect();
        names.sort();
        names.dedup();
        // (each of them is drawn: only when somebody is new)
        if self.faced.iter().map(String::as_str).ne(names.iter().copied()) {
            self.faced = names.iter().map(|n| n.to_string()).collect();
            self.faces = pic::Faces::new(self.faced.iter().map(String::as_str));
        }
    }

    /// What stands in the categories, in its order. Keep the scroll order within each review tier on refresh.
    fn stock(&mut self) {
        for kind in 0..KINDS.len() {
            let now: Vec<String> = shelf::of(&self.apps, kind as u8).into_iter().map(|a| a.key.clone()).collect();
            let order = &mut self.order[kind];
            if self.shop.goal() != kind || self.shop.lists[kind].offset() <= 0.0 || order.is_empty() {
                *order = now;
            } else {
                order.retain(|k| now.contains(k));
                let more: Vec<String> = now.into_iter().filter(|k| !order.contains(k)).collect();
                order.extend(more);
                let reviewed: std::collections::HashSet<_> = self.apps.iter().filter(|a| a.reviewed).map(|a| &a.key).collect();
                order.sort_by_key(|k| !reviewed.contains(k));
            }
        }
        // (what is found among them is another as well, and nobody typed: it stands there)
        if self.finding() && self.seek() {
            self.sift.stands();
        }
    }
    /// What fits what is typed. True: that is something else than before.
    fn seek(&mut self) -> bool {
        self.find.said = self.find.typed.trim().to_string();
        let mut found: Vec<String> = shelf::search(&self.apps, &self.find.said).into_iter().map(|a| a.key.clone()).collect();
        if found.is_empty() && self.find.said.chars().count() < SAYS_NONE {
            // (nobody is told after a letter that there is nothing: what stood there stays)
            found.clone_from(&self.order[self.shop.goal()]);
        }
        self.find.finds(found)
    }

    /// All of them anew (tests lay out a store of their own).
    #[cfg(test)]
    pub fn stock_all(&mut self) {
        self.order = Default::default();
        self.stock();
    }

    /// What the search finds with what is typed, or that there is none any more: what is on the page and fits goes to its new place, the rest goes, and what else fits comes.
    fn look_for(&mut self, f: &Typography) {
        let (is, stood) = (self.finding(), self.finds);
        let kind = Scr::Kind(self.shop.goal() as u8);
        let of = |finds: bool| if finds { Scr::Found } else { kind };
        let (was, off) = (self.page(f, of(stood)), self.down_of(of(stood)));
        let new = is && self.seek() || is != stood;
        self.finds = is;
        if !new {
            return;
        }
        self.changed();
        if self.still || self.behind || !self.stack.is_empty() {
            return self.sift.stands();
        }
        let (page, foot, now) = (self.page(f, of(is)), self.bar_top() + HIDES, self.time());
        self.sift.turns(was, off, &page, self.down_of(of(is)), foot, now);
    }

    // ------------------------------------------------------------ who is who

    fn number(all: &RefCell<Vec<String>>, name: &str) -> u16 {
        let mut all = all.borrow_mut();
        all.iter().position(|k| k == name).unwrap_or_else(|| {
            all.push(name.to_string());
            all.len() - 1
        }) as u16
    }
    /// The number of an application, the same for as long as the store is open.
    pub fn no(&self, app: &App) -> u16 {
        Self::number(&self.keys, &app.key)
    }
    pub fn app(&self, n: u16) -> Option<&App> {
        let keys = self.keys.borrow();
        let key = keys.get(n as usize)?;
        self.apps.iter().find(|a| a.key == *key)
    }
    pub fn who(&self, name: &str) -> u16 {
        Self::number(&self.names, name)
    }
    fn name(&self, n: u16) -> String {
        self.names.borrow().get(n as usize).cloned().unwrap_or_default()
    }
    fn mine(&self, app: &App) -> bool {
        app.own || !app.by.is_empty() && app.by.eq_ignore_ascii_case(&self.me)
    }
    /// The Store's entry of it, under the name it goes by here.
    fn entry(&self, app: &App) -> Option<Entry> {
        self.store.entries.iter().find(|e| e.key == app.key).cloned().map(|e| Entry { title: app.name.clone(), from: e.from.clone().or_else(|| (!app.repo.is_empty()).then(|| app.repo.clone())), ..e })
    }

    /// The page in front.
    pub fn scr(&self) -> Scr {
        self.stack.last().map_or_else(|| self.first(), |o| o.scr)
    }
    /// The page all others lie on: a category, what was found, or what is behind the phone key.
    pub fn first(&self) -> Scr {
        match (self.behind, self.phone.goal()) {
            (true, 0) => Scr::My,
            (true, _) => Scr::Board,
            _ if self.finding() => Scr::Found,
            _ => Scr::Kind(self.shop.goal() as u8),
        }
    }
    /// Something is typed: what it finds is to be seen, and no category.
    pub fn finding(&self) -> bool {
        self.find.open && !self.find.typed.trim().is_empty()
    }
    pub fn list(&mut self) -> &mut Scroller {
        let finding = self.finding();
        match self.stack.last_mut() {
            Some(o) => &mut o.scroll,
            None if self.behind => self.phone.list(),
            None if finding => &mut self.find.list,
            None => self.shop.list(),
        }
    }
    pub fn list_ref(&self) -> &Scroller {
        match self.stack.last() {
            Some(o) => &o.scroll,
            None if self.behind => self.phone.list_ref(),
            None if self.finding() => &self.find.list,
            None => self.shop.list_ref(),
        }
    }
    /// How far down one of the first pages is.
    pub fn down_of(&self, scr: Scr) -> f32 {
        match scr {
            Scr::Kind(k) => self.shop.lists[k as usize].shown(),
            Scr::Found => self.find.list.shown(),
            Scr::My => self.phone.lists[0].shown(),
            Scr::Board => self.phone.lists[1].shown(),
            _ => self.list_ref().shown(),
        }
    }
    /// The application whose page is open.
    pub fn shown(&self) -> Option<&App> {
        self.stack.iter().rev().find_map(|o| if let Scr::App(n) | Scr::Versions(n) = o.scr { Some(n) } else { None }).and_then(|n| self.app(n))
    }

    // ------------------------------------------------------------ the pages

    pub fn page(&self, f: &Typography, scr: Scr) -> Page {
        match scr {
            Scr::Kind(k) => self.kind(f, k as usize),
            Scr::Found => self.found(f),
            Scr::My => self.my(f),
            Scr::Board => self.board(),
            Scr::App(n) => self.one(f, n),
            Scr::Versions(n) => self.past(f, n),
            Scr::Full => Page { full: true, ..Page::new(800.0, false) },
            Scr::Add => self.adding(f),
            Scr::Person(n) => self.person(n),
        }
    }

    /// What kind of app it is, as a sign: that is said to the phone with what is one's own (`fp.mine.ID`). What is drawn is the sign it has everywhere (`marked`).
    pub fn sign(&self, app: &App) -> String {
        if p::has_sign(&app.sign) { app.sign.clone() } else { KINDS[app.kind as usize].1.into() }
    }
    fn sign_for(&self, app: &App) -> String {
        if self.none.contains(&app.key) { self.marked(app) } else { String::new() }
    }

    /// Whole phones, always two in a row: name and maker under each.
    fn phones(&self, page: &mut Page, apps: &[&App]) {
        let card = |a: &&App| Card { pic: a.key.clone(), sign: self.sign_for(a), first: a.name.clone(), second: format!("@{}", a.by), hit: Some(Hit::App(self.no(a))) };
        page.phones(apps.iter().map(card).collect(), false);
    }

    fn kind(&self, f: &Typography, kind: usize) -> Page {
        let mut page = Page::new(VIEW, false);
        page.height = FIRST;
        let apps: Vec<&App> = self.order[kind].iter().filter_map(|k| self.apps.iter().find(|a| a.key == *k)).collect();
        self.phones(&mut page, &apps);
        if apps.is_empty() {
            page.height = 300.0;
            let loading = self.store.refreshing;
            page.middle(f, 0.0, if !self.store.remote.is_empty() { "No apps yet" } else if loading { "Loading" } else { "No connection" });
            if self.store.remote.is_empty() && !loading {
                page.key(24.0, "Try again", "turn", false, Some(Hit::Retry));
            } else if !self.store.remote.is_empty() {
                page.violet(24.0, "Make one", Hit::Make);
            }
        }
        page.height += OVER_BAR;
        page
    }

    /// What was found, under the field: the same phones.
    fn found(&self, f: &Typography) -> Page {
        let view = if self.find.up { keyboard::TOP as f32 / violet::faceplate::SCALE } else { VIEW };
        let mut page = Page::new(view, false);
        page.height = FOUND;
        let apps: Vec<&App> = self.find.found.iter().filter_map(|k| self.apps.iter().find(|a| a.key == *k)).collect();
        self.phones(&mut page, &apps);
        if apps.is_empty() {
            page.height = 220.0;
            page.middle(f, 0.0, &format!("No results for “{}”", self.find.said));
            page.violet(24.0, "Make it with Violet", Hit::Make);
        }
        page.height += OVER_BAR;
        page
    }

    /// The name over a group of rows.
    fn label(page: &mut Page, text: &str) {
        let first = page.height <= FIRST;
        page.add(if first { st::UNDER } else { st::APART }, 20.0, El::Sub(text.into()), None);
        page.height += st::UNDER;
    }
    /// Another row of a group.
    fn row(page: &mut Page, first: bool, h: f32, el: El, hit: Option<Hit>) {
        page.add(if first { 0.0 } else { p::GAP }, h, el, hit);
    }
    /// The word at the end of the row that was added last.
    fn pill(page: &mut Page, h: f32, word: &'static str, hit: Hit) {
        Self::key_in(page, h, Own::Pill(word), hit);
    }
    /// A key at the end of the row that was put on the page last.
    fn key_in(page: &mut Page, h: f32, key: Own, hit: Hit) {
        page.at(TX + TW - 116.0, page.height - h, 116.0, h, El::Own(key), Some(hit));
    }

    fn my(&self, f: &Typography) -> Page {
        // (which of the two pages this is the head says)
        let mut page = Page::new(VIEW, false);
        page.height = FIRST - 12.0;
        Self::label(&mut page, "Installed");
        let from = page.height;
        // (each with the room under it: so what goes takes all of its own along, wherever it stood)
        let step = p::ROW_H + p::GAP;
        for (i, app) in self.installed().into_iter().enumerate() {
            self.closing(&mut page, i, step);
            let n = self.no(app);
            let (second, trail) = if self.store.removing.contains(&app.key) {
                ("Deleting".to_string(), Trail::Going)
            } else if let Some(goal) = self.comes(&app.key) {
                (goal.says().word.clone(), Trail::Share(goal.share().unwrap_or_default()))
            } else {
                // (a newer one takes the place of the word that opens it, as on its page; and what went wrong stands under its name for a moment)
                let why = self.wrong.as_ref().filter(|w| w.0 == app.key && w.2.elapsed() < WRONG).map(|w| w.1.to_string());
                (why.unwrap_or_else(|| self.under_its_name(f, app)), if self.update(app).is_some() { Trail::Pill("Update", Hit::Renew(n)) } else { Trail::Pill("Open", Hit::Start(n)) })
            };
            page.row(0.0, El::Row { sign: self.marked(app), face: false, first: app.name.clone(), second, trail }, Some(Hit::App(n)));
            page.height += p::GAP;
        }
        self.closing(&mut page, usize::MAX, step);
        if page.height > from {
            page.height -= p::GAP;
        } else {
            Self::row(&mut page, true, LINE_H, El::Line { name: "No apps yet".into(), value: "Get one".into(), leads: false }, Some(Hit::Shop));
        }
        self.made_by_me(&mut page, f);
        page.height += OVER_BAR;
        page
    }
    /// What the list of what is installed holds: first what is on its way.
    fn installed(&self) -> Vec<&App> {
        self.apps.iter().filter(|a| !a.here && self.comes(&a.key).is_some()).chain(shelf::here(&self.apps)).collect()
    }
    /// Its line in that list, as wide as there is room between the sign and the word at the end.
    fn under_its_name(&self, f: &Typography, app: &App) -> String {
        if app.indexed {
            if let Some(e) = self.entry(app).filter(|e| !e.revoked) {
                if let Some(p) = e.preview {
                    if let Some(label) = p.installed_label() {
                        return p::short(f, &label, TW - p::BY_SIGN - p::end_of(p::ROW_H) - 12.0 - p::pill_width(f, "Update"));
                    }
                }
            }
        }
        let line = if !app.line.is_empty() { app.line.clone() } else if self.mine(app) { "Made by me".into() } else if !app.by.is_empty() { format!("@{}", app.by) } else { "Added by Violet".into() };
        p::short(f, &line, TW - p::BY_SIGN - p::end_of(p::ROW_H) - 12.0 - p::pill_width(f, if self.update(app).is_some() { "Update" } else { "Open" }))
    }
    /// The row that is on its way out, where it stood before row `i` (or after the last): those under it come up as it goes.
    fn closing(&self, page: &mut Page, i: usize, step: f32) {
        let Some(c) = self.closes.as_ref().filter(|c| c.at == i || i == usize::MAX && c.at >= self.installed().len()) else { return };
        let (y, gone) = (page.height, c.gone.value.clamp(0.0, 1.0));
        page.at(TX, y, TW, p::ROW_H, El::Row { sign: c.sign.clone(), face: false, first: c.first.clone(), second: c.second.clone(), trail: Trail::None }, None);
        page.at(TX, y, TW, p::ROW_H, El::Own(Own::Gone((gone * 1.6).min(1.0))), None);
        page.height = y + step * (1.0 - gone);
    }
    fn board(&self) -> Page {
        let mut page = Page::new(VIEW, false);
        let at = self.people.iter().position(|p| p.name.eq_ignore_ascii_case(&self.me));
        let points = |i: usize| self.people.get(i).map_or(0, |p| p.points);
        let (figure, say) = match at {
            Some(0) => (points(0), "your points: you lead".to_string()),
            Some(i) => (points(i - 1) - points(i) + 1, format!("points to pass @{}", self.people[i - 1].name)),
            None => (points(0), self.people.first().map_or("Loading".into(), |p| format!("@{} leads", p.name))),
        };
        // (what one sees of the figure begins where the phones of the first page do: its line has so much over it)
        let top = FIRST - OVER_FIGURE;
        page.at(X, top, W, 64.0, El::Big(count(figure as u64), " pt"), None);
        page.at(X, top + 68.0, W, 20.0, El::Centre(say, SOFT), None);
        page.height = top + st::FIGURE_H + st::APART;
        for (i, who) in self.people.iter().enumerate() {
            Self::row(&mut page, i == 0, 86.0, El::Own(Own::Board(i, Some(i) == at)), Some(Hit::Person(self.who(&who.name))));
        }
        page.height += OVER_BAR;
        page
    }

    fn person(&self, n: u16) -> Page {
        let mut page = Page::new(800.0, true);
        let name = self.name(n);
        page.at(132.0, 48.0, 96.0, 96.0, El::Own(Own::Face(name.clone())), None);
        page.at(X, 158.0, W, 22.0, El::Title(format!("@{name}")), None);
        let place = self.people.iter().position(|p| p.name.eq_ignore_ascii_case(&name));
        let made = shelf::by(&self.apps, &name);
        let under = match place {
            Some(i) => format!("{} on the leaderboard", ["First", "Second", "Third", "Fourth", "Fifth"].get(i).map_or(format!("{}th", i + 1), |s| s.to_string())),
            None => if made.is_empty() { "Not in the store yet" } else { "In the store" }.into(),
        };
        page.at(X, 182.0, W, 20.0, El::Centre(under, SOFT), None);
        page.height = 202.0;
        if let Some(i) = place {
            page.at(X, 238.0, W, 64.0, El::Big(count(self.people[i].points as u64), ""), None);
            page.at(X, 308.0, W, 20.0, El::Centre("points".into(), SOFT), None);
            page.height = 328.0;
        }
        if !made.is_empty() {
            Self::label(&mut page, &if made.len() == 1 { "One app".into() } else { counted(made.len() as u64, "app") });
        }
        self.phones(&mut page, &made);
        page.height += REST;
        page
    }

    // ------------------------------------------------------------ one application

    /// What an application's one key is to be, and what it does. It stands where it is whatever happens to the application, and nothing
    /// comes up under it (the owner, 25 December: "it just should just be downloading"; to delete it is on My apps and on Home).
    fn goal(&self, app: &App) -> (Goal, Hit) {
        let s = &self.store;
        let key = |says: Says, hit| (Goal::Key(says), hit);
        if s.removing.contains(&app.key) {
            return (Goal::Off(Says::word("Deleting")), Hit::Do);
        }
        if let Some(goal) = self.comes(&app.key).or_else(|| self.wrong(&app.key)) {
            return (goal, if app.here { Hit::Update } else { Hit::Do });
        }
        match app.here {
            true if self.brought.as_ref() != Some(&app.key) && self.update(app).is_some() => key(Says::icon("Update", "get"), Hit::Update),
            true => key(Says::word("Open"), Hit::Do),
            false if s.entries.iter().any(|e| e.key == app.key && e.unavailable().is_some()) =>
                (Goal::Off(Says::word("Unavailable")), Hit::Do),
            false if s.no_release.contains(&app.key) => key(Says::violet("Build it with Violet"), Hit::Do),
            false if app.indexed => key(Says::icon("Get", "get"), Hit::Do),
            false => key(Says::icon("Install", "get"), Hit::Do),
        }
    }
    /// How much of something that is on its way to the phone is there. Nobody knows how long the phone takes then to put it into its place. It is an update if it takes the place of an older one;
    /// one that is asked for among the versions of an application is installed, wherever it stands among them.
    pub fn comes(&self, key: &str) -> Option<Goal> {
        let wanted = self.wants.as_ref().is_some_and(|w| w.0 == key).then_some(&InstallStage::Checking);
        let stage = self.store.downloading.get(key).or(wanted)?;
        let brings = self.bringing.as_ref().filter(|b| b.0 == key);
        let newer = self.apps.iter().find(|a| a.key == key && a.here).is_some_and(|a| brings.is_none_or(|b| self.update(a).as_ref() == Some(&b.1)));
        let says = Says::word(if newer { "Updating" } else { "Installing" });
        let share = match stage {
            InstallStage::Checking => 0.0,
            InstallStage::Downloading(pct) => *pct as f32 / 100.0,
            InstallStage::Installing if self.lands.get(key).is_some_and(|at| at.elapsed() > LANDS) => return Some(Goal::Lands(says)),
            InstallStage::Installing => 1.0,
        };
        Some(Goal::Comes(says, share))
    }
    /// What went wrong with it just now.
    fn wrong(&self, key: &str) -> Option<Goal> {
        self.wrong.as_ref().filter(|(of, _, at)| of == key && at.elapsed() < WRONG).map(|(_, words, _)| Goal::Off(Says::word(*words)))
    }

    /// That key as it stands now: on its way there, if its page is or was open.
    fn arrival(&self, key: &str, goal: &Goal) -> Arrival {
        self.arrivals.get(key).cloned().unwrap_or_else(|| Arrival::new(goal))
    }
    /// Which key is on a page, and what it is to be.
    fn key_on(&self, scr: Scr) -> Option<(String, Goal)> {
        match scr {
            Scr::App(n) => self.app(n).map(|a| (a.key.clone(), self.goal(a).0)),
            _ => None,
        }
    }
    fn key_in_front(&self) -> Option<(String, Goal)> {
        self.key_on(self.scr())
    }
    /// A page comes up, for the first time or again: its key and its picture stand there as things are now.
    pub fn stands(&mut self, scr: Scr) {
        if let Some((key, goal)) = self.key_on(scr) {
            self.arrivals.entry(key).and_modify(|a| a.again(&goal)).or_insert_with(|| Arrival::new(&goal));
        }
    }
    /// Something is on its way to the phone, and My apps is in front, where a light runs through the row of each; or the page on which its link is.
    fn rows_go(&self) -> bool {
        let link = |k: &String| k == crate::SHEET_KEY;
        !self.still && match self.scr() {
            Scr::My => self.store.downloading.keys().any(|k| !link(k)),
            Scr::Add => self.store.downloading.keys().any(link),
            _ => false,
        }
    }
    /// The first application of the category that stands in front, when nothing else does.
    pub fn first_in_sight(&self) -> Option<u16> {
        if !self.stack.is_empty() || self.behind || self.find.open {
            return None;
        }
        let key = self.order[self.shop.goal()].first()?;
        self.apps.iter().find(|a| a.key == *key).map(|a| self.no(a))
    }
    /// What that key says while it waits for a finger to get something with it.
    pub fn says(&self) -> Option<Says> {
        match self.key_in_front()?.1 {
            Goal::Key(says) if says.icon == "get" => Some(says),
            _ => None,
        }
    }
    /// One frame of it. True while it moves.
    pub fn flow(&mut self, now: Instant) -> bool {
        let others = self.rows_go() || self.pics.values().any(|p| p.there() < 1.0);
        let Some((key, goal)) = self.key_in_front() else { return others };
        let arrival = self.arrivals.entry(key).or_insert_with(|| Arrival::new(&goal));
        let moves = arrival.go(&goal, now, self.still);
        if arrival.arrived() {
            fp::feel::haptic("success");
        }
        moves || others
    }
    /// Whether it does, or is about to.
    pub fn flows(&self) -> bool {
        self.rows_go() || self.key_in_front().is_some_and(|(key, _)| self.arrivals.get(&key).is_some_and(Arrival::moving))
    }

    // ------------------------------------------------------------ the question

    /// Before application `n` is deleted: the one box the whole system asks with.
    fn ask_first(&mut self, f: &Typography, n: u16) {
        self.question = self.asks(f, n);
    }
    fn asks(&self, f: &Typography, n: u16) -> Option<(String, Question)> {
        let app = self.app(n)?;
        let (key, sign) = (app.key.clone(), self.marked(app));
        let line = if app.own { "What you saved in it goes with it. It is only on this phone." } else { "What you saved in it goes with it." };
        let ask = Question::new(f, fp::look::exchanged(), format!("Delete {}?", app.name), line, "Keep", "Delete");
        Some((key, ask.sign(|cv, x, y, side, ink| p::sign(cv, &sign, x, y, side, 0.0, true, ink))))
    }
    /// A touch while it is up. True when something on the page changes with it.
    fn answers(&mut self, f: &Typography, kind: u16, x: f32, y: f32, t_us: u64) -> bool {
        let Some((key, ask)) = &mut self.question else { return false };
        match ask.touch(kind, x, y, t_us) {
            Some(Said::Yes) => {}
            Some(Said::Row(n)) => {
                self.chose(f, n);
                return false;
            }
            _ => return false,
        }
        // (the box stays until it is done)
        ask.busy();
        let key = key.clone();
        if let Some(entry) = self.apps.iter().find(|a| a.key == key).cloned().and_then(|a| self.entry(&a)) {
            self.store.remove_installed(&entry);
        }
        self.changed();
        true
    }

    // ------------------------------------------------------------ touch

    /// What stands at the head as it is to be drawn, over a page that is `off` down; `glass` and `cross` are how far those are pressed.
    pub fn bar(&self, open: f32, behind: f32) -> Bar<'_> {
        Bar {
            y: self.bar_top(),
            open,
            behind,
            sides: Some(&self.words[1]),
            kind: self.white[0].seen(&self.words[0].places, Some(self.shop.at())),
            side: self.white[1].seen(&self.words[1].places, Some(self.phone.at())),
            typed: self.find.shows(),
            glass: self.press.of(if self.behind { &Hit::Back } else { &Hit::Glass }),
            cross: self.press.of(&Hit::Cross),
            ..Bar::new(&self.words[0])
        }
    }
    pub fn bar_top(&self) -> f32 {
        bar::top(&self.find.keyboard, self.find.open)
    }
    /// What of it is at (x, y), as it is or will be.
    fn at_bar(&self, x: f32, y: f32) -> Option<Part> {
        self.bar(0.0, 0.0).at([x, y], self.find.open, self.behind)
    }

    /// Whether what is at (x, y) takes a finger sideways itself: the head with its white tile and its field, the leaderboard, which is pushed
    /// back to My apps beside it, the field an address is written into, the keyboard. Everywhere else a finger that goes across swipes back.
    pub fn takes_sideways(&self, f: &Typography, x: f32, y: f32) -> bool {
        if self.typing() && y * violet::faceplate::SCALE >= keyboard::TOP as f32 {
            return true;
        }
        if self.written().is_some_and(|(field, text, _)| field.over(text, x, y)) {
            return true;
        }
        match self.stack.last() {
            None => self.behind && self.phone.goal() > 0 || self.at_bar(x, y).is_some(),
            Some(_) => self.typing() && self.page(f, Scr::Add).put.iter().any(|q| matches!(q.el, El::Own(Own::Write { .. })) && (q.y..q.y + q.h).contains(&(y + self.list_ref().shown()))),
        }
    }

    pub fn hit(&self, f: &Typography, x: f32, y: f32) -> Option<(Hit, bool)> {
        let (scr, off) = (self.scr(), self.list_ref().shown());
        // (what was found has no head)
        if self.stack.is_empty() && scr != Scr::Found {
            // (they are the page's: one pushes that from them as well)
            let near = |left: f32| (x - left - 22.0).hypot(y + off - p::DISC_Y - 22.0) < 28.0;
            if near(X) {
                return Some((if self.behind { Hit::Back } else { Hit::Phone }, true));
            }
            if near(304.0) && !self.behind {
                return Some((Hit::Plus, true));
            }
        }
        self.page(f, scr).hit(x, y, off, Hit::Back)
    }
    /// Where on the screen the key is that `hit` presses. None: it is a row, or a phone.
    pub fn key_of(&self, f: &Typography, hit: Hit) -> Option<[f32; 4]> {
        let up = self.list_ref().shown();
        let disc = |x: f32| Some([x, p::DISC_Y - up, 44.0, 44.0]);
        let part = |part: Part| Some(self.bar(0.0, 0.0).place(part));
        match hit {
            Hit::Back | Hit::Phone if self.stack.is_empty() => return disc(X),
            Hit::Plus if self.stack.is_empty() => return disc(304.0),
            Hit::Glass => return part(Part::Glass),
            Hit::Cross => return part(Part::Cross),
            _ => {}
        }
        let (page, off) = (self.page(f, self.scr()), self.list_ref().shown());
        page.key_of(f, hit, off, Hit::Back).or_else(|| {
            page.put.iter().rev().find_map(|q| match word_of(&q.el) {
                Some(word) if q.hit == Some(hit) => {
                    let w = p::pill_width(f, word);
                    Some([q.x + q.w - p::end_of(q.h) - w, q.y - off + p::end_of(q.h), w, 40.0])
                }
                _ => None,
            })
        })
    }
    /// A finger is on this now.
    fn press(&mut self, f: &Typography, hit: Hit) -> Option<(Hit, [f32; 4])> {
        self.pressed = Some(hit);
        let key = self.key_of(f, hit).map(|at| (hit, at));
        if key.is_some() {
            self.press.down(hit);
        }
        key
    }
    /// The row a finger is on (a key says itself how it stands: `press`).
    pub fn row_pressed(&self) -> Option<Hit> {
        self.pressed.filter(|_| self.down.as_ref().is_some_and(|d| d.key.is_none()))
    }
    /// It is on nothing any more: what it does belongs to something else.
    fn lets_go(&mut self) {
        self.pressed = None;
        self.press.up();
        if let Some(d) = &mut self.down {
            d.key = None;
        }
    }

    /// Whether the keyboard is up for what is typed on this page.
    pub fn typing(&self) -> bool {
        match self.stack.last() {
            Some(o) => o.scr == Scr::Add && self.links,
            None => self.find.open && self.find.up && !self.behind,
        }
    }
    /// What stands before the caret.
    pub fn typed(&self) -> &str {
        self.written().map_or("", |(field, text, _)| field.before(text))
    }
    /// The field one writes in, what stands in it, and its keyboard.
    pub fn written(&self) -> Option<(&Field, &str, &Keyboard)> {
        match self.stack.last() {
            Some(_) => self.typing().then_some((&self.link_field, self.link.as_str(), &self.link_keys)),
            None => (self.find.open && !self.behind).then_some((&self.find.field, self.find.typed.as_str(), &self.find.keyboard)),
        }
    }
    pub fn keyboard(&mut self) -> &mut Keyboard {
        if self.stack.is_empty() { &mut self.find.keyboard } else { &mut self.link_keys }
    }

    pub fn touch(&mut self, f: &Typography, kind: u16, x: f32, y: f32, t_us: u64) -> Option<Ask> {
        let now = Instant::now();
        self.quiet = false;
        if self.question.is_some() {
            self.quiet = !self.answers(f, kind, x, y, t_us);
            return None;
        }
        // the words of the search or of an address, and what is taken of them
        if self.written().is_some() {
            let (field, text) = if self.stack.is_empty() { (&self.find.field, &mut self.find.typed) } else { (&self.link_field, &mut self.link) };
            if let Some(did) = field.touch(text, kind, x, y) {
                self.cancel_touch();
                self.quiet = !matches!(did, Did::Caret(_) | Did::Put { .. });
                match did {
                    Did::Caret(_) if self.stack.is_empty() => self.find.keys(true),
                    Did::Put { .. } if self.stack.is_empty() => self.look_for(f),
                    Did::Put { .. } => self.link_forgets(),
                    _ => {}
                }
                self.fit(f);
                return None;
            }
        }
        match kind {
            TOUCH_DOWN => {
                self.lets_go();
                // (from here on the page is where the finger has it)
                self.opens.lets_go();
                let mut d = Down { at: (x, y), ..Down::default() };
                d.trail.start(t_us, x, y);
                if self.stack.is_empty() {
                    if let Some(part) = self.at_bar(x, y) {
                        d.hold = Hold::Bar(part);
                        if matches!(part, Part::Kind(_) | Part::Side(_)) {
                            // (a finger on the white shape has it where it took it, and the pages with it; one anywhere else among the words has it come, and the page of the one it leaves comes then)
                            let bar = self.bar(0.0, 0.0);
                            let (a, b) = if self.behind { bar.side } else { bar.kind }.along();
                            let took = (a..b).contains(&x);
                            let from = if took { x - (a + b) / 2.0 } else { 0.0 };
                            d.hold = Hold::White { took, from };
                            self.takes_white(x - from);
                        }
                        d.key = match part {
                            Part::Glass => self.press(f, Hit::Glass),
                            Part::Cross => self.press(f, Hit::Cross),
                            _ => None,
                        };
                        self.quiet = true;
                        self.down = Some(d);
                        return None;
                    }
                }
                let hit = self.hit(f, x, y);
                let view = self.page(f, self.scr()).view;
                d.in_list = y < view && !matches!(hit, Some((_, false)));
                d.may_push = d.in_list && self.stack.is_empty() && !self.find.open && (SIDE..360.0 - SIDE).contains(&x);
                let caught = d.in_list && self.list().down(y, t_us, now);
                // (whoever stops a page that runs means that page, and not the one beside it)
                d.may_push &= !caught;
                if let Some((hit, _)) = hit.filter(|_| !caught) {
                    d.key = self.press(f, hit);
                }
                // (a thumb may roll on a round key, as on one of any other page)
                d.may_push &= !matches!(hit, Some((Hit::Phone | Hit::Plus | Hit::Back, _)));
                self.quiet = !caught;
                self.down = Some(d);
                None
            }
            TOUCH_MOVE => {
                // (the finger is laid down again below: what it does concerns the rest of the page)
                let mut d = self.down.take()?;
                d.trail.add(t_us, x, y);
                let (dx, dy) = (x - d.at.0, y - d.at.1);
                let side = dx.abs() > dy.abs() * 1.1;
                // (a key goes a little way with the finger, so only up and down is a list pulled from under it)
                let far = if d.key.is_some() && !d.may_push { dy.abs() > gesture::SLOP && !side } else { dx.hypot(dy) > gesture::SLOP };
                match d.hold {
                    Hold::White { took, from } => {
                        d.moved |= dx.abs() >= 6.0;
                        self.quiet = true;
                        // (off the bar, up or down, it chooses nothing until it comes back; but not with the pages in hand)
                        if took && d.moved || (self.bar_top() - OFF_BAR..).contains(&y) {
                            self.takes_white(x - from);
                        } else {
                            self.white_goes_home();
                        }
                        self.pushes = (took && d.moved).then_some(dx.clamp(-6.0, 6.0));
                    }
                    Hold::Bar(_) => self.stays_on(&d, x, y),
                    Hold::Side => self.strip().pull(dx),
                    // (there is nothing at the left of My apps: that way the page is swiped back, show.rs)
                    Hold::Open if d.may_push && far && dx.abs() > dy.abs() * ACROSS && !(self.behind && self.phone.goal() == 0 && dx > 0.0) => {
                        // (one to one from here on, what it took to know that taken out)
                        d.hold = Hold::Side;
                        d.at.0 += dx.signum() * gesture::SLOP;
                        let dx = x - d.at.0;
                        d.key = None;
                        self.lets_go();
                        self.list().cancel(now);
                        let behind = usize::from(self.behind);
                        let strip = self.strip();
                        strip.grab();
                        strip.pull(dx);
                        let at = strip.at();
                        self.white[behind].goes_with_pages(&self.words[behind].places, at);
                    }
                    Hold::Open if d.in_list && far => {
                        d.hold = Hold::List;
                        d.key = None;
                        self.lets_go();
                        // (what was found is looked at: the keyboard makes room)
                        if self.stack.is_empty() && self.find.open && self.find.up {
                            self.find.keys(false);
                            self.fit(f);
                        }
                        if self.typing() {
                            self.writes_link(false);
                        }
                        self.list().moved(y, t_us);
                    }
                    // (a list that was caught on its way is the finger's at once)
                    Hold::Open if d.in_list && !self.list_ref().tracking() => {
                        self.list().sample(y, t_us);
                        self.stays_on(&d, x, y);
                    }
                    Hold::Open | Hold::List if d.in_list => self.list().moved(y, t_us),
                    _ => self.stays_on(&d, x, y),
                }
                self.down = Some(d);
                None
            }
            TOUCH_UP => {
                let mut d = self.down.take()?;
                let pressed = self.pressed.take();
                self.press.up();
                d.trail.add(t_us, x, y);
                match d.hold {
                    Hold::Side => {
                        let speed = d.trail.velocity().0;
                        if self.strip().let_go(speed) {
                            fp::feel::haptic("tick");
                            self.turned(f);
                        }
                        self.at_rest();
                        return None;
                    }
                    Hold::White { took, .. } => {
                        self.pushes = None;
                        let (behind, speed) = (usize::from(self.behind), d.trail.velocity().0);
                        if !self.white[behind].held() {
                            return None;
                        }
                        let to = self.white[behind].lets_go(&self.words[behind].places, if d.moved { speed } else { 0.0 });
                        // (touched where it is open already: back to its top)
                        if took && !d.moved && to == self.strip().goal() {
                            return (self.list_ref().offset() > 0.0).then_some(Ask::Glide(0.0));
                        }
                        // (it ticked as the shape came over that one)
                        if self.strip().go(to) {
                            self.turned(f);
                        }
                        self.fit(f);
                        return None;
                    }
                    // (behind the phone key the way back stands in the place of the glass)
                    Hold::Bar(Part::Glass) if self.behind => return self.act(f, pressed.map(|_| Hit::Back)?),
                    Hold::Bar(part) => {
                        self.at_the_bar(f, part, pressed.is_some(), x, y);
                        return None;
                    }
                    _ => {}
                }
                if d.in_list {
                    self.list().up(t_us, now);
                }
                // (a tap beside the phones: the keyboard goes)
                if pressed.is_none() && d.in_list && d.hold == Hold::Open && self.stack.is_empty() && self.find.up && !self.list_ref().moving() {
                    self.find.keys(false);
                    self.fit(f);
                }
                if pressed.is_none() && d.hold == Hold::Open && self.typing() && self.scr() == Scr::Add {
                    self.writes_link(false);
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

    /// The finger that came down on a key moves: near it the key stays down; farther off it is at rest and nothing will happen, until
    /// the finger comes back.
    fn stays_on(&mut self, d: &Down, x: f32, y: f32) {
        self.quiet = true;
        let Some((hit, at)) = d.key else { return };
        // (clearly across it is a swipe, also where no page lies under this one)
        let (on, was) = (page::on_key(at, x, y) && !(d.in_list && fp::back::across(x - d.at.0, y - d.at.1)), self.pressed.is_some());
        if on && !was {
            self.pressed = Some(hit);
            self.press.back();
        } else if !on && was {
            self.pressed = None;
            self.press.leave();
        }
    }

    /// The pages side by side that are in front: the categories, or what is behind the phone key.
    fn strip(&mut self) -> &mut Strip {
        if self.behind { &mut self.phone } else { &mut self.shop }
    }
    /// Another page of those side by side; the white shape flies to its word.
    pub fn turn_to(&mut self, f: &Typography, to: usize) {
        let (n, at) = (usize::from(self.behind), self.strip().at());
        self.white[n].is_with(&self.words[n].places, at);
        if self.strip().go(to) {
            fp::feel::haptic("tick");
            self.white[n].flies(&self.words[n].places, to);
            self.turned(f);
        }
    }
    /// The white shape is with a finger at `x`; a tick as it is over another word.
    fn takes_white(&mut self, x: f32) {
        let (n, at) = (usize::from(self.behind), self.strip().at());
        self.white[n].is_with(&self.words[n].places, at);
        if self.white[n].goes(&self.words[n].places, x) {
            fp::feel::haptic("tick");
        }
    }
    /// No finger means anything in the bar any more: it goes back to the page that is in front.
    fn white_goes_home(&mut self) {
        let (n, goal) = (usize::from(self.behind), self.strip().goal());
        if self.white[n].held() {
            self.white[n].flies(&self.words[n].places, goal);
        }
    }
    /// The white shapes one picture further, and the pages with the one that is pulled along. True: one of them is on its way.
    pub fn whites_go_on(&mut self, now: Instant) -> bool {
        let mut goes = false;
        for (n, strip) in [&mut self.shop, &mut self.phone].into_iter().enumerate() {
            let (white, places) = (&mut self.white[n], &self.words[n].places);
            goes |= white.moving();
            white.step(now, places, Some((strip.at(), !strip.moving() && !strip.held())));
            if self.still {
                white.at_once();
            }
            if let Some(slack) = self.pushes.filter(|_| n == usize::from(self.behind)) {
                strip.hold(selector::between(places, white.at() - slack));
            }
        }
        goes
    }
    /// Something of the bar is another than in the last picture, or was.
    pub fn whites_move(&self) -> bool {
        self.white.iter().any(|w| w.moving() || w.held())
    }
    fn turned(&mut self, f: &Typography) {
        if !self.behind {
            if let Some(file) = looks::kept("kind") {
                violet::shop::apart::write(file, KINDS[self.shop.goal()].0.into());
            }
        }
        self.at_rest();
        self.fit(f);
    }
    /// Where nothing is to move by itself the pages are at once where they are going.
    fn at_rest(&mut self) {
        if self.still {
            let strip = self.strip();
            strip.put(strip.goal());
        }
    }

    /// A finger lifted from the bar where it came down; `on`: it is still on the key there.
    fn at_the_bar(&mut self, f: &Typography, part: Part, on: bool, x: f32, y: f32) {
        if !on && (matches!(part, Part::Glass | Part::Cross) || self.at_bar(x, y) != Some(part)) {
            return;
        }
        match part {
            Part::Glass => self.search(f, true),
            Part::Field => self.find.keys(true),
            Part::Cross => self.search(f, false),
            // (the white shape has those: `Hold::White`)
            Part::Kind(_) | Part::Side(_) => {}
        }
        self.fit(f);
    }

    /// The search opens or goes. (The category under it stays where it was.)
    pub fn search(&mut self, f: &Typography, open: bool) {
        fp::feel::haptic("tick");
        if open {
            // (it stands from then on)
            let at = self.shop.list_ref().offset().max(0.0);
            self.shop.list().set(at);
        }
        self.find.opens(open);
        if open {
            self.shop.put(self.shop.goal());
        }
        self.look_for(f);
        self.fit(f);
    }
    pub fn cancel_touch(&mut self) {
        self.lets_go();
        if let Some((_, ask)) = &mut self.question {
            ask.cancel();
        }
        let held = self.down.take().map(|d| d.hold);
        self.pushes = None;
        if matches!(held, Some(Hold::Side | Hold::White { .. })) {
            for (n, strip) in [&mut self.shop, &mut self.phone].into_iter().enumerate() {
                strip.let_go(0.0);
                if self.white[n].held() {
                    self.white[n].flies(&self.words[n].places, strip.goal());
                }
            }
        }
        self.list().cancel(Instant::now());
    }

    fn ask(&mut self, text: &str) {
        self.store.ask(text);
    }

    pub fn act(&mut self, f: &Typography, hit: Hit) -> Option<Ask> {
        fp::feel::haptic("tick");
        self.changed();
        let app = self.shown().cloned();
        let entry = app.as_ref().and_then(|a| self.entry(a));
        match hit {
            Hit::Back if self.stack.is_empty() => return Some(Ask::Behind(false)),
            Hit::Shop => return Some(Ask::Behind(false)),
            Hit::Back => return Some(Ask::Close),
            Hit::Phone => return Some(Ask::Behind(true)),
            Hit::Plus => return Some(Ask::Open(Scr::Add, hit)),
            Hit::Glass | Hit::Cross => {}
            Hit::App(n) => return Some(Ask::Open(Scr::App(n), hit)),
            Hit::Person(n) => return Some(Ask::Open(Scr::Person(n), hit)),
            Hit::Forks => return Some(Ask::Glide(self.where_is(f, &|e| matches!(e, El::Tree(_)), 120.0))),
            Hit::Rest => self.shows_the_rest(),
            Hit::Versions(_) => return Some(Ask::Open(Scr::Versions(self.no(&app?)), hit)),
            Hit::Row(n) => self.opens_row(f, n as usize),
            Hit::Take(n) => return self.takes(n as usize),
            Hit::Start(n) => {
                let id = self.app(n)?.id.clone();
                self.store.open(&id);
            }
            Hit::Renew(n) => {
                let entry = self.app(n).and_then(|a| self.entry(a))?;
                self.store.message.clear();
                (self.wrong, self.bringing) = (None, None);
                self.store.update_installed(&entry);
            }
            Hit::Star if !stars::paired() => {
                let _ = fp::request_open("agent");
            }
            Hit::Star => {
                let app = app?;
                self.stars.turn(&app.repo, app.stars);
            }
            Hit::Full => return Some(Ask::Open(Scr::Full, hit)),
            Hit::Do => {
                let (app, entry) = (app?, entry?);
                self.store.message.clear();
                (self.wrong, self.bringing) = (None, None);
                if app.here { self.store.open(&app.id) } else { self.store.fetch(&entry) }
            }
            Hit::ReleaseChoice => self.store.release_choice(&entry?),
            Hit::Update => {
                self.store.message.clear();
                (self.wrong, self.bringing) = (None, None);
                let app = app?;
                if self.store.page.as_ref().is_some_and(|p| p.protected_update) {
                    self.wrong = Some((app.key, in_short("fresh installs only"), Instant::now()));
                } else {
                    self.store.update_installed(&entry?);
                }
            }
            Hit::Delete(n) => {
                self.store.message.clear();
                self.ask_first(f, n);
            }
            Hit::Mod => {
                // (one's own is changed as it is, and nobody else's)
                let app = app?;
                let own = self.mine(&app);
                self.ask(&if own { format!("Change {}: ", app.name) } else { format!("Mod github.com/{} for me. Copy it to my GitHub and change this: ", app.repo) });
            }
            Hit::Add(n) => self.adds(n),
            // (the top edge says that it was copied, as of everything that is)
            Hit::Link(n) => {
                if let Err(why) = violet::clip::copy(&format!("https://github.com/{}", self.app(n)?.repo)) {
                    println!("store: the link is not copied: {why:?}");
                }
            }
            Hit::Make => {
                let what = if self.finding() { self.find.typed.trim().to_string() } else { String::new() };
                self.ask(&format!("Make an app for my phone: {what}"));
            }
            Hit::Address => {
                self.writes_link(true);
                // (the field is seen while one writes in it)
                if self.list_ref().offset() > 0.0 {
                    return Some(Ask::Glide(0.0));
                }
            }
            Hit::Paste => {
                self.link = self.pasted.clone().unwrap_or_default();
                self.link_field.clear();
                self.link_forgets();
            }
            Hit::Empty => {
                self.link_left = std::mem::take(&mut self.link);
                self.link_field.clear();
                self.link_forgets();
            }
            Hit::Go => {
                if crate::github::index::enabled() { self.store.page = None; }
                self.gets_link();
                if crate::github::index::enabled() {
                    self.learn();
                    if let Some(page) = self.store.page.as_ref() {
                        if let Some(a) = self.apps.iter().find(|a| a.key == page.id) {
                            return Some(Ask::Open(Scr::App(self.no(a)), hit));
                        }
                    }
                }
            }
            Hit::Retry => self.store.start_refresh(),
        }
        self.fit(f);
        None
    }

    pub fn open(&mut self, f: &Typography, scr: Scr, by: Option<Hit>) {
        self.question = None;
        match scr {
            Scr::App(n) => {
                if let Some(app) = self.app(n).cloned() {
                    // (the Store keeps the page's facts: what was installed from where, its versions)
                    self.store.page = None;
                    self.store.message.clear();
                    self.brought = None;
                    self.inspects(&app);
                    self.looks.open(&app, self.follows(&app));
                }
            }
            Scr::Versions(_) => self.opens = Opens::default(),
            Scr::Add => self.link_begins(),
            _ => {}
        }
        self.stack.push(Over { scr, scroll: Scroller::new(800.0, 0.0), by });
        self.stands(scr);
        self.ask_github();
        self.fit(f);
    }

    pub fn close(&mut self, f: &Typography) {
        self.question = None;
        if let Some(Scr::App(_)) = self.stack.pop().map(|o| o.scr) {
            self.store.page = None;
            self.store.message.clear();
        }
        // (from its maker, or from its versions, back to the application's page)
        if let Some(app) = self.shown().cloned() {
            self.inspects(&app);
        }
        self.fit(f);
    }

    /// What lies behind the phone key comes to the front, or goes.
    pub fn go_behind(&mut self, f: &Typography, on: bool) {
        if on && self.find.open {
            self.search(f, false);
        }
        self.behind = on;
        if on {
            self.looks.board();
            self.ask_github();
        } else {
            self.store.message.clear();
        }
        self.fit(f);
    }

    /// The Store keeps the facts of a page: what was installed from where, its versions. Where one is on GitHub that somebody put here themselves, the
    /// shelf knows.
    fn inspects(&mut self, app: &App) {
        self.store.inspect(&app.key);
        if let Some(page) = self.store.page.as_mut().filter(|p| p.id == app.key) {
            page.repo = Some(app.repo.clone()).filter(|r| !r.is_empty());
        }
    }
    /// Version `at` of the list takes the place of the one that is here. (Whoever wants it said so once, on a page that says which one it is; the
    /// Store's other face asks twice.)
    fn brings(&mut self, entry: &crate::catalogue::Entry, at: usize) {
        self.store.select_version(entry, at);
        if !self.store.fetching.contains_key(&entry.key) {
            self.store.select_version(entry, at);
        }
        self.brought = Some(entry.key.clone());
    }
    /// The list of the versions is there of which one is wanted: that one is fetched, or the key says why not.
    fn fetches_wanted(&mut self) -> bool {
        let Some((key, number)) = self.wants.clone() else { return false };
        let page = self.store.page.as_ref().filter(|p| p.id == key);
        if page.is_some_and(|p| p.versions_loading) {
            return false;
        }
        self.wants = None;
        // (somebody has left the page: they want it no more)
        let Some(page) = page else { return true };
        let guarded = page.protected_update;
        let at = match &page.versions {
            Some(Ok(all)) => all.iter().position(|v| version(&v.tag) == number).ok_or("not found".to_string()),
            Some(Err(why)) => Err(why.clone()),
            None => Err("not found".into()),
        };
        let entry = self.store.entries.iter().find(|e| e.key == key).cloned();
        let why = match (at, entry) {
            (Ok(at), Some(entry)) => {
                self.brings(&entry, at);
                (!self.store.fetching.contains_key(&key)).then_some(if guarded { "fresh installs only" } else { "" }.to_string())
            }
            (Err(why), _) => Some(why),
            _ => Some(String::new()),
        };
        if let Some(why) = why {
            println!("store: version {number} of {key}: {why}");
            (self.brought, self.wrong) = (None, Some((key, in_short(&why), Instant::now())));
        }
        true
    }

    /// The lists know how far they scroll (after something on the page changed).
    pub fn fit(&mut self, f: &Typography) {
        if self.scr() == Scr::Add {
            self.link_fits(f);
        }
        let page = self.page(f, self.scr());
        let (view, max) = (page.view, page.max());
        if self.stack.is_empty() && self.finding() && !self.behind {
            return self.find.fit(view, max);
        }
        self.list().resize(view, max);
    }
    /// One picture further: the keyboard of the search, and what goes with it.
    pub fn keys_go_on(&mut self, f: &Typography, now: Instant) {
        if self.find.step(now) {
            self.fit(f);
        }
    }

    /// How far the page has to go so that the first of `what` stands `under` from its top.
    fn where_is(&self, f: &Typography, what: &dyn Fn(&El) -> bool, under: f32) -> f32 {
        let page = self.page(f, self.scr());
        let y = page.put.iter().find(|p| what(&p.el)).map_or(0.0, |p| p.y - under);
        y.clamp(0.0, page.max())
    }

    /// For legacy entries only, GitHub is asked for the figures of what its owner made, and of what is on this phone, one after the other: the one whose page is open first, then those
    /// that are old. (Where the list of them is not looked at, only those on this phone of which nothing is known yet, that changed since, or
    /// that are a day old: My Violet shows them. Of what others made the list of the store says when it changed last, so without that nobody asks.) It is not asked again
    /// within a minute, not before it answers again, and the last questions of the hour are kept for getting applications.
    pub fn ask_github(&mut self) {
        let now = violet::time::now_utc();
        if self.asking.is_some() || matches!(self.why, Some(Why::Limit(until)) if until > now) {
            return;
        }
        let old = |a: &&App, most: i64| {
            let age = self.kept.get(&a.repo).map_or(i64::MAX, |f| (now - f.at).abs());
            !a.indexed && !a.own && !a.repo.is_empty() && age > most && self.tried.get(&a.repo).is_none_or(|t| t.elapsed() > Duration::from_secs(60))
        };
        let open = self.stack.last().and_then(|o| if let Scr::App(n) | Scr::Versions(n) = o.scr { self.app(n) } else { None }).filter(|a| self.follows(a) && old(a, made::PAGE_OLD));
        let few = self.left.is_some_and(|n| n <= made::LEFT);
        let changed = |a: &&App| self.kept.get(&a.repo).is_some_and(|f| f.at < a.pushed);
        let due = |a: &&App| match self.kept.get(&a.repo) {
            Some(_) if !self.mine(a) => changed(a) && old(a, made::PAGE_OLD),
            _ if self.behind => old(a, made::LIST_OLD),
            _ => a.here && (old(a, made::AT_ALL_OLD) || changed(a) && old(a, made::PAGE_OLD)),
        };
        let next = open.or_else(|| (!few && self.why.is_none()).then(|| self.followed().into_iter().find(due)).flatten()).cloned();
        if let Some(app) = next {
            self.tried.insert(app.repo.clone(), Instant::now());
            self.asking = Some(app.repo.clone());
            self.looks.made(&app);
        }
    }

    /// The pictures of the phones that are to be seen now or next. (Worked out when another page, or another part of one, is in
    /// front, and when something came; not for every frame.)
    pub fn pictures(&mut self, f: &Typography) {
        let here = Some((self.scr(), (self.list_ref().offset() / 100.0) as i32, if self.finding() { self.find.said.clone() } else { String::new() }));
        // (while phones go to their places for a letter nothing is asked for and nothing let go of: nobody would unpack it before they stand)
        if self.looked == here || self.sift.moving() && !self.list_ref().moving() && !self.list_ref().tracking() {
            return;
        }
        self.looked = here;
        let mut near: Vec<String> = Vec::new();
        let mut see = |page: Page, off: f32, over: f32, under: f32| {
            near.extend(page.put.iter().filter(|p| p.y < off + under && p.y + p.h > off - over).filter_map(|p| match &p.el {
                El::Phone { pic, .. } => Some(pic.clone()),
                // (the page a row leads to comes in with its picture on it)
                El::Row { .. } | El::Own(Own::Signed { .. } | Own::Mine(_)) if p.y < off + 800.0 && p.y + p.h > off => match p.hit {
                    Some(Hit::App(n)) => self.app(n).map(|a| a.key.clone()),
                    _ => None,
                },
                _ => None,
            }));
        };
        see(self.page(f, self.scr()), self.list_ref().shown(), 200.0, 1100.0);
        if self.stack.is_empty() && !self.behind {
            // (the categories beside this one, as they stand: a finger may push them in at any time)
            let here = self.shop.goal();
            for kind in [here.wrapping_sub(1), here + 1].into_iter().filter(|k| *k < KINDS.len()) {
                see(self.page(f, Scr::Kind(kind as u8)), self.shop.lists[kind].shown(), 0.0, 700.0);
            }
        } else if let Some(o) = self.stack.len().checked_sub(2).map(|n| &self.stack[n]) {
            see(self.page(f, o.scr), o.scroll.shown(), 0.0, 800.0);
        } else {
            see(self.page(f, self.first()), self.down_of(self.first()), 0.0, 800.0);
        }
        near.extend(self.shown().map(|a| a.key.clone()));
        // (and what a letter in the search may bring in stands there with its picture on it: asked for after those, and unpacked while nothing moves, shop/pics.rs `gives_way`)
        if self.stack.is_empty() && !self.behind {
            let here = self.shop.goal();
            for key in self.order[here].iter().chain(self.order.iter().flatten()) {
                if near.len() >= AHEAD {
                    break;
                } else if !near.contains(key) {
                    near.push(key.clone());
                }
            }
        }
        let far = pics::trim(&mut self.pics, &near);
        self.looks.gone(&far);
        for key in near {
            if !self.pics.contains_key(&key) {
                if let Some(app) = self.apps.iter().find(|a| a.key == key) {
                    self.looks.want(app);
                }
            }
        }
    }

    /// What came from the network or the installer since. True when a page looks different now.
    pub fn poll(&mut self, f: &Typography) -> bool {
        let mut new = false;
        if self.stars.waiting() && self.news.1.elapsed() > Duration::from_secs(1) {
            let n = stars::news();
            if n != self.news.0 && self.stars.hear() {
                new = true;
                // (its place on the page stays as it is: what is wrong is said where the phone says everything)
                // (under this store's own name and sign: `top::say` is for Home, Settings and Violet, runtime/open/sysui.rs `may`)
                top::live(Some(&Say::note("GitHub did not take the star", "Is it connected on your Mac?")));
            }
            self.news = (n, Instant::now());
        }
        // (its page stands open, and GitHub could not be reached: it is asked again by and by)
        if self.asked.elapsed() > Duration::from_secs(10) {
            self.asked = Instant::now();
            self.ask_github();
        }
        if self.wrong.as_ref().is_some_and(|w| w.2.elapsed() >= WRONG) {
            self.wrong = None;
            new = true;
        }
        new |= self.worked(f) || self.taken_back();
        new |= self.fetches_wanted();
        while let Ok(got) = self.looks.got.try_recv() {
            new = true;
            match got {
                Got::Look(key, Some(pic)) => {
                    self.none.remove(&key);
                    // (somebody sees its phone, empty until now: it fades in there)
                    let off = self.list_ref().shown();
                    if !self.still && !self.pics.contains_key(&key) && self.page(f, self.scr()).put.iter().any(|p| matches!(&p.el, El::Phone { pic, .. } if *pic == key) && p.y < off + 800.0 && p.y + p.h > off) {
                        pic.comes();
                    }
                    self.pics.insert(key, pic);
                }
                Got::Look(key, None) => {
                    self.none.insert(key);
                }
                Got::About(key, a) => {
                    self.about.insert(key, a);
                }
                Got::Made(repo, said) => self.told(repo, said),
                Got::Board(raw) => {
                    if let Some(people) = board::parse(&raw) {
                        if let Some(file) = looks::kept("board") {
                            violet::shop::apart::write(file, raw);
                        }
                        self.people = people;
                        self.known();
                    }
                }
            }
        }
        if new {
            self.looked = None;
            self.changed();
            self.fit(f);
        }
        new
    }

    /// What the installer and the list of the store have done since. True when they did something.
    fn worked(&mut self, f: &Typography) -> bool {
        let asked = self.store.refreshing;
        let by_link = self.scr() == Scr::Add && self.store.sheet_busy;
        let on_its_way: Vec<String> = self.store.fetching.keys().chain(self.store.downloading.keys()).cloned().collect();
        let deleting: Vec<(String, Closes)> = self.installed().iter().enumerate().filter(|(_, a)| self.store.removing.contains(&a.key)).map(|(at, a)| (a.key.clone(), Closes { at, sign: self.marked(a), first: a.name.clone(), second: self.under_its_name(f, a), gone: Motion::at(0.0) })).collect();
        // (the page it is installed from says itself when it is there)
        self.store.felt = self.key_in_front().is_some();
        if !violet::shop::meter::part("worker", || self.store.poll_worker()) {
            return false;
        }
        let now = Instant::now();
        if asked && !self.store.refreshing {
            self.stars.listed();
        }
        let by_link = by_link && !self.store.sheet_busy && self.store.sheet_no_release.is_none() && self.store.message.is_empty() && self.store.address.is_empty();
        self.landing(now);
        if self.store.renewed { violet::shop::meter::part("learn", || self.learn()) } else { self.changed() }
        for (key, row) in deleting {
            if self.store.removing.contains(&key) {
                continue;
            }
            if self.apps.iter().any(|a| a.key == key && a.here) {
                self.not_deleted(f, key);
                continue;
            }
            if let Some((_, ask)) = self.question.as_mut().filter(|(k, _)| *k == key) {
                ask.done();
            }
            // (its row stands there until the box goes, and closes then: show.rs `step`)
            if !self.still && self.scr() == Scr::My {
                self.closes = Some(row);
            }
            if let Some(gone) = self.store.deleted.as_ref().filter(|d| d.key == key) {
                ask::deleted(&gone.id, &gone.title, gone.undo);
                self.asked_back = Instant::now();
            }
        }
        // (what was asked for did not come: its key says why, in as many words as it has room for)
        for key in on_its_way.iter().filter(|k| !self.store.fetching.contains_key(*k) && !self.store.downloading.contains_key(*k)) {
            if !self.store.message.is_empty() {
                self.wrong = Some((key.clone(), in_short(&self.store.message), now));
                // (nothing was brought: a newer one is still to be had)
                self.brought = self.brought.take().filter(|b| b != key);
                println!("store: {key}: {}", self.store.message);
                if key != crate::SHEET_KEY {
                    self.store.message.clear();
                }
            }
        }
        // (it came by its address: its own page has the rest to say)
        let came = self.store.came.take();
        if by_link {
            self.link.clear();
            if let Some(n) = came.and_then(|id| self.apps.iter().find(|a| a.here && a.id == id)).map(|a| self.no(a)) {
                self.stack.pop();
                self.open(f, Scr::App(n), None);
            }
            self.fit(f);
        }
        true
    }
    /// What has come goes into its place: since when each of them does.
    pub fn landing(&mut self, now: Instant) {
        self.lands.retain(|k, _| self.store.downloading.contains_key(k));
        for (key, _) in self.store.downloading.iter().filter(|(_, s)| **s == InstallStage::Installing) {
            self.lands.entry(key.clone()).or_insert(now);
        }
    }
    /// What the installer said last went wrong with this one, or nothing did.
    #[cfg(test)]
    pub fn wrong_for_test(&mut self, key: &str) {
        self.wrong = (!key.is_empty()).then(|| (key.to_string(), in_short(&std::mem::take(&mut self.store.message)), Instant::now()));
    }
    /// Undo was touched at the top edge: the application is back, with all that was saved in it. True when it is.
    fn taken_back(&mut self) -> bool {
        let Some(gone) = self.store.deleted.as_mut().filter(|d| d.undo) else { return false };
        if self.asked_back.elapsed() < Duration::from_millis(200) {
            return false;
        }
        self.asked_back = Instant::now();
        if !gone.undo_requested {
            let said = top::answers();
            if !said.iter().any(|(key, what)| ask::is_undo(key, what)) {
                if !said.is_empty() {
                    self.store.deleted = None;
                }
                return false;
            }
            gone.undo_requested = true;
        }
        let Some(restored) = crate::github::take_back(&gone.id, gone.receipt.as_ref()) else { return false };
        if restored { ask::is_back(&gone.id, &gone.title) } else { ask::too_late() }
        self.store.deleted = None;
        self.closes = None;
        self.store.enter();
        self.learn();
        true
    }
    /// It is still there: the box says so, with why.
    fn not_deleted(&mut self, f: &Typography, key: String) {
        let why = std::mem::take(&mut self.store.message);
        println!("store: {key} stays: {why}");
        if self.question.as_ref().is_none_or(|(k, _)| *k != key) {
            if let Some(n) = self.apps.iter().find(|a| a.key == key).map(|a| self.no(a)) {
                self.ask_first(f, n);
            }
        }
        if let Some((_, ask)) = &mut self.question {
            ask.failed(f, "It could not be deleted", "Restart the phone and try again.");
        }
    }

    /// GitHub answered for `repo`, or did not.
    pub fn told(&mut self, repo: String, said: Result<(made::Figures, Option<u32>), Why>) {
        self.changed();
        self.asking = None;
        match said {
            Ok((figures, left)) => {
                let now = violet::time::now_utc();
                (self.why, self.left) = (None, left);
                self.gone.remove(&repo.to_lowercase());
                self.kept.learn(&repo, figures, now, self.clock.day(now));
                self.tells_whose();
            }
            Err(why @ Why::Answer(_)) => {
                self.gone.insert(repo.to_lowercase(), why);
            }
            Err(why) => self.why = Some(why),
        }
        self.ask_github();
    }

    /// To the page of application `id` of this phone.
    pub fn led(&mut self, f: &Typography, id: &str) {
        let Some(app) = self.apps.iter().find(|a| a.here && a.id == id).cloned() else { return };
        self.stack.clear();
        let n = self.no(&app);
        self.open(f, Scr::App(n), None);
    }

    /// Somebody was sent here ("ui.store"): "ID" is the page of an application, and "ID@NUMBER" that version of it, which takes the place of the one
    /// that is here (My Violet's "Go back to this": apps/open/myviolet/src/hub.rs `Hit::Take`).
    pub fn leads(&mut self, f: &Typography, asked: &str) {
        let (id, number) = asked.split_once('@').map_or((asked, None), |(id, number)| (id, Some(number)));
        self.led(f, id);
        let Some((app, number)) = self.shown().filter(|a| a.id == id && !a.own).cloned().zip(number) else { return };
        if let Some(entry) = self.store.entries.iter().find(|e| e.key == app.key).cloned() {
            self.store.request_number(&entry, number);
            self.wants = Some((app.key.clone(), number.to_string()));
            self.bringing = Some((app.key, number.to_string()));
            self.stands(self.scr());
        }
    }

    /// The Store is seen again. Home may have asked for one application's page.
    pub fn seen(&mut self, f: &Typography) {
        fp::refresh();
        self.brought = None;
        self.store.enter();
        self.clock = Clock::read();
        // (whoever left to copy a link comes back with it)
        self.pasted = self.copied();
        // (whatever stood in the way of GitHub may be gone)
        if !matches!(self.why, Some(Why::Limit(_))) {
            self.why = None;
        }
        self.tried.clear();
        if self.store.last_refresh.is_none_or(|at| at.elapsed() > Duration::from_secs(60)) {
            self.store.start_refresh();
            let (pics, about) = (&self.pics, &self.about);
            self.looks.again(&|k: &str| pics.contains_key(k) || about.contains_key(k.trim_end_matches('?')));
        }
        self.learn();
        if let Some(entry) = self.store.suggestion.take() {
            if let Some(app) = self.apps.iter().find(|a| a.key == entry.key).cloned() {
                let n = self.no(&app);
                self.stack.clear();
                self.open(f, Scr::App(n), None);
            }
        }
        // (24 Dec) the agent leads to what it has just made ("ui.store", taken once: agent/src/pages/act.rs)
        let asked = violet::sys("get ui.store");
        let asked = asked.trim();
        if !matches!(asked, "" | "-") && !asked.starts_with("error") {
            let _ = violet::sys("set ui.store -");
            self.leads(f, asked);
        }
        if let Some(app) = self.shown().cloned() {
            if self.store.page.as_ref().is_none_or(|p| p.id != app.key) {
                self.store.page = None;
                self.inspects(&app);
            }
        }
        self.ask_github();
        self.fit(f);
    }

    pub fn key(&mut self, f: &Typography, key: Key) {
        if key == Key::Go {
            if self.scr() == Scr::Add {
                // (what it leads to is seen, with its key)
                self.writes_link(false);
            } else {
                // (what was found has the whole screen)
                self.find.keys(false);
                self.fit(f);
            }
            return;
        }
        if self.stack.is_empty() {
            // (what a letter moves, moves from now on: counted from the first of several, pictures were unpacked in the middle of the third)
            pics::begins();
            self.find.press(key);
            self.look_for(f);
        } else {
            self.link_field.press(&mut self.link_keys, key, &mut self.link, 120);
            self.link_forgets();
        }
        self.fit(f);
    }

    /// What was touched on `scr`, which stands `off` down: its box on the screen, and the phone in it where there is one.
    pub fn origin(&self, f: &Typography, scr: Scr, off: f32, hit: Hit) -> Option<(Origin, Option<Phone>)> {
        if hit == Hit::Plus {
            return Some((Origin { at: [304.0, p::DISC_Y - off, 44.0, 44.0], corner: 22.0, fill: st::TILE }, None));
        }
        let page = self.page(f, scr);
        let put = page.put.iter().rev().find_map(|q| {
            let [x, y, w, h] = [q.x, q.y - off, q.w, q.h];
            match &q.el {
                El::Row { trail: Trail::Pill(word, own), .. } if *own == hit => {
                    let wide = p::pill_width(f, word);
                    Some((Origin::pill([x + w - p::end_of(h) - wide, y + p::end_of(h), wide, 40.0]), None))
                }
                El::Tree(rows) => rows.iter().position(|r| r.0 == Some(hit)).map(|i| (Origin::row([x, y + p::BRANCH_IN + p::BRANCH_H * i as f32, w, p::BRANCH_H]), None)),
                _ if q.hit != Some(hit) => None,
                El::Phone { pic, focus, .. } => Some((Origin::row([x, y, w, pics::tall(w)]), Some(Phone { key: pic.clone(), at: [x, y, w], blur: focus.blur }))),
                El::Bring(_) => Some((Origin::pill([x, y, w, h]), None)),
                // (a figure stands on the page itself: there is no box to come out of)
                El::Figure(..) => Some((Origin { fill: st::GROUND, ..Origin::row([x, y, w, h]) }, None)),
                El::Own(own @ (Own::Pill(word) | Own::Black(word))) => {
                    let wide = p::pill_width(f, word);
                    let key = Origin::pill([x + w - p::end_of(h) - wide, y + p::end_of(h), wide, 40.0]);
                    Some((if let Own::Black(_) = own { Origin { fill: p::Look::DARK.rest, ..key } } else { key }, None))
                }
                El::Own(Own::Board(_, true)) => Some((Origin { fill: st::CHOSEN, ..Origin::row([x, y, w, h]) }, None)),
                El::Key { look, .. } => Some((Origin { at: [x, y, w, h], corner: st::FOOT_CORNER, fill: look.rest }, None)),
                El::Arrival(arrival, _) => Some((Origin { at: [x, y, w, h], corner: st::FOOT_CORNER, fill: arrival.ground() }, None)),
                _ => Some((Origin::row([x, y, w, h]), None)),
            }
        })?;
        // (what has gone out of sight meanwhile is no place to go back into)
        let [_, y, _, h] = put.0.at;
        (y + h > 0.0 && y < 800.0).then_some(put)
    }

    /// The one phone of a page, where it stands. (As large as the glass its picture is always sharp: that is what one opened it for.)
    pub fn large(&self, f: &Typography, scr: Scr, off: f32) -> Option<Phone> {
        if scr == Scr::Full {
            return self.shown().map(|a| Phone { key: a.key.clone(), at: [0.0, 0.0, 360.0], blur: 0.0 });
        }
        matches!(scr, Scr::App(_)).then(|| self.page(f, scr).put.iter().find_map(|q| if let El::Phone { pic, focus, .. } = &q.el { Some(Phone { key: pic.clone(), at: [q.x, q.y - off, q.w], blur: focus.blur }) } else { None })).flatten()
    }
}

/// A phone on a page: which application's, where its screen stands (its left, top and width), and how far out of focus its picture is.
#[derive(Clone)]
pub struct Phone {
    pub key: String,
    pub at: [f32; 3],
    pub blur: f32,
}

/// What went wrong, in as few words as a key has room for.
/// The word a key at the end of a row says, if `el` is one.
fn word_of(el: &El) -> Option<&'static str> {
    match el {
        El::Own(Own::Pill(word) | Own::Black(word)) => Some(word),
        El::Own(Own::Under(_, what)) => if let Own::Pill(word) | Own::Black(word) = **what { Some(word) } else { None },
        _ => None,
    }
}
pub fn in_short(why: &str) -> &'static str {
    let why = why.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| why.contains(w));
    if has(&["install timed out", "approval timed out", "approval expired", "install permission timed out"]) {
        "Timed out, retry"
    } else if has(&["permission"]) {
        "Not allowed"
    } else if has(&["another install is still in progress"]) {
        "Install busy, try again"
    } else if has(&["rate limit"]) {
        "Too many downloads, try later"
    } else if has(&["no app storage", "too many", "no space"]) {
        "No room on the phone"
    } else if has(&["network", "interrupted", "truncated", "offline"]) {
        "No connection"
    } else if has(&["no release", "no compatible", "not an aarch64", "not an armv7"]) {
        "No build for this phone yet"
    } else if has(&["not found"]) {
        "Not on GitHub any more"
    } else if has(&["fresh installs only", "remove existing version"]) {
        "Existing app kept"
    } else {
        "Could not install it"
    }
}

/// "21,350".
pub fn count(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}
/// "1 app", "1,204 downloads".
fn counted(n: u64, word: &str) -> String {
    format!("{} {word}{}", count(n), if n == 1 { "" } else { "s" })
}
/// A version as a number: a tag is written v1.2, or violetos-aarch64-v0.23.0-beta.
pub fn version(tag: &str) -> String {
    let begins = |i: &usize| {
        let (before, rest) = tag.split_at(*i);
        let (word, digits) = (before.ends_with(['v', 'V']), rest.chars().take_while(char::is_ascii_digit).count());
        let apart = before.trim_end_matches(['v', 'V']).chars().last().is_none_or(|c| !c.is_ascii_alphanumeric());
        // (a number behind a v, or one with a point in it)
        digits > 0 && apart && (word || before.is_empty() || rest[digits..].starts_with('.'))
    };
    tag.char_indices().map(|(i, _)| i).find(begins).map_or(tag, |i| &tag[i..]).to_string()
}

/// What an application may use, in a word; empty for what says nothing to its owner.
fn use_word(cap: &str) -> String {
    match cap {
        "net" => "Internet".into(),
        "location" => "Location".into(),
        "mic" | "microphone" => "Microphone".into(),
        "camera" => "Camera".into(),
        "bluetooth" => "Bluetooth".into(),
        "audio-out" | "audio" => "Sound".into(),
        _ => String::new(),
    }
}
