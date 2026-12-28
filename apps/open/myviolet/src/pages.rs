//! The pages of My Violet (version 13, pieces 381 and 386, version 14, 410 and 411, and version 20, 573): what stands on each and
//! where, in points from the top of what scrolls, and what a touch there does. They are built as the pages of the stores are: the title in
//! the middle, one thing under it, then rows. The page of an app and the one of its versions are the App Store's own, laid out and drawn by the same code (`Shop`; violet::shop::product
//! and versions). The owner, 27 December, late: "I want that one to look like the App Store's detail page of an app, not like yours with this grey box around the icon".
//! `Facts` says what there is to say; what nobody knows is left out, and leaves no gap.
use crate::facts::{about, count, lower, many, span, Does, Facts, Thing, Version, Way, HERE};
use crate::kit::{APART, GAP, ROW, UNDER, W, X};
use std::rc::Rc;
use violet::{
    faceplate::{
        building::{Build, Stage},
        snap, studio as st, Typography,
    },
    phone,
    shop::{
        arrival::{Arrival, Goal},
        page,
        parts::{self as sp, Says},
        product::{self, Act, Fact, From, Product},
        versions::{self, Opens, Versions},
    },
    Rect,
};

/// Which page it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scr {
    First,
    /// What was made, and under it what was changed: seen from the first of the two on, or from the second.
    Apps(usize),
    /// One of them, by its id, and its versions.
    App(String),
    Versions(String),
    /// Violet and her Mac.
    Mac,
    /// What the phone is called, to be typed there.
    Phone,
    Battery,
    Storage,
}
impl Scr {
    /// The app it is about.
    pub fn app(&self) -> Option<&str> {
        match self {
            Scr::App(id) | Scr::Versions(id) => Some(id),
            _ => None,
        }
    }
}

/// What a touch does.
#[derive(Clone, Debug, PartialEq)]
pub enum Hit {
    Back,
    /// One of the pages of Settings.
    Settings(&'static str),
    /// To Violet: what she makes now, or what somebody wants.
    Violet,
    /// Connect a Mac.
    Pair,
    Open(Scr),
    /// The same page from something else that leads there.
    From(&'static str, Scr),
    /// Time Machine; and what came from the OS Store, there, by its place in it.
    Time,
    Changes(String),
    /// An app opens, out of its row or its key; or out of its phone.
    Start(String),
    Phone(String),
    /// Violet changes it.
    Mod(String),
    /// The round key in the corner of its page: the rest of what one does with it.
    Rest(String),
    /// A row of its versions opens, or closes, by its place; and the key in one, or the black key of the app that says Update: that version, by its name, takes the place of the one that is here.
    Row(u8),
    Take(String, String),
    Name(String),
    PhoneName,
    Store(String),
    Unpair,
    Model,
}

/// What stands before the name of a row.
#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    None,
    Sign(String),
    /// Violet's own, her ring.
    Ring,
    /// It is being made: her ring, which closes as far as it is.
    Made,
}

#[derive(Clone, Debug, PartialEq)]
pub enum El {
    /// Violet's ring, and under it what she does.
    Violet,
    /// A thin figure in the middle, and a word under it.
    Figure(String, &'static str),
    Label(&'static str),
    /// One large thin figure with what it is counted in, and a line under it, both in the middle.
    Big(String),
    Say(String),
    Row { mark: Mark, name: String, value: String, middle: bool },
    /// The phone and its Mac; the battery, black from its left as far as `full` (points).
    Pair,
    Level { full: f32 },
    /// What the shape over it is called, and a line under that.
    Head(String, String),
    /// There is nothing: a name and a line in the middle.
    Nothing(&'static str, &'static str),
}

/// The one black key of a page, at the foot of the glass: what scrolls goes behind it.
#[derive(Clone, Debug, PartialEq)]
pub struct Foot {
    pub word: &'static str,
    /// It hands something to Violet: her ring is in it. Else a line sign, or none.
    pub hers: bool,
    pub icon: &'static str,
    pub hit: Hit,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Put {
    pub at: [f32; 4],
    pub el: El,
    pub hit: Option<Hit>,
}

/// A page of the App Store's own kind (violet::shop::page), and what a touch on each of its parts does here.
pub struct Shop {
    pub page: page::Page<Act, ()>,
    does: Vec<(Act, Hit)>,
}
impl Shop {
    pub fn does(&self, act: Act) -> Option<&Hit> {
        self.does.iter().find(|d| d.0 == act).map(|d| &d.1)
    }
    fn act(&self, hit: &Hit) -> Option<Act> {
        self.does.iter().find(|d| d.1 == *hit).map(|d| d.0)
    }
    /// What lies under (x, y), and whether that scrolls.
    fn at(&self, x: f32, y: f32, off: f32) -> Option<(Hit, bool)> {
        let (act, scrolls) = self.page.hit(x, y, off, Act::Back)?;
        Some((self.does(act)?.clone(), scrolls))
    }
    /// Where on the glass something stands that does `hit`, and whether it is a key, which grows under a finger.
    pub fn place(&self, f: &Typography, hit: &Hit, off: f32) -> Option<([f32; 4], bool)> {
        let act = self.act(hit)?;
        let key = self.page.key_of(f, act, off, Act::Back).map(|at| (at, true));
        key.or_else(|| self.page.put.iter().find(|q| q.hit == Some(act)).map(|q| ([q.x, q.y - off, q.w, q.h], false)))
    }
    /// What of the glass is another when that is pressed.
    pub fn room(&self, f: &Typography, hit: &Hit, off: f32) -> Option<Rect> {
        let (at, _) = self.place(f, hit, off)?;
        Some(self.page.edges(off).reach(page::room(at)))
    }
}

/// One page laid out.
#[derive(Clone, Default)]
pub struct Page {
    pub put: Vec<Put>,
    pub height: f32,
    /// Its name in the middle of its head, and a line under that.
    pub name: String,
    pub line: String,
    pub foot: Option<Foot>,
    /// It is a page of the App Store's kind: then nothing else stands on it.
    pub shop: Option<Rc<Shop>>,
}

/// Where a page's name stands, the way back, and where a page begins: as in the stores.
pub const NAME_Y: f32 = sp::NAME_Y;
pub const BACK: [f32; 4] = [sp::X, sp::DISC_Y, 44.0, 44.0];
/// Where what stands at the head ends, over what scrolls there.
pub const HEAD: f32 = sp::DISC_Y + 44.0;
const TOP: f32 = sp::BELOW;
/// Violet's ring on the first page: how large its box is, its middle from the top of what is hers there, and where the words under it begin.
const RING_TOP: f32 = 88.0;
pub const RING: f32 = 164.0;
pub const RING_Y: f32 = 82.0;
pub const SAYS_Y: f32 = 160.0;
/// The shape of the battery; its cap takes the last of its width.
pub const LEVEL: [f32; 2] = [204.0, 96.0];
pub const CAP: f32 = 14.0;
/// The key at the foot: 12 from the glass on three sides. What scrolls comes to rest so far over it.
pub const KEY: [f32; 4] = [st::FOOT_SIDE, 800.0 - st::FOOT_BOTTOM - st::KEY_H, 360.0 - 2.0 * st::FOOT_SIDE, st::KEY_H];
const OVER_KEY: f32 = 28.0;
/// So many apps have a row of their own in the storage; the others share one.
const LARGEST: usize = 6;

impl Page {
    fn put(&mut self, at: [f32; 4], el: El, hit: Option<Hit>) {
        self.put.push(Put { at, el, hit });
    }
    /// `el` under what is there, as wide as the page's boxes.
    fn add(&mut self, gap: f32, h: f32, el: El, hit: Option<Hit>) {
        let y = self.height + gap;
        self.put([X, y, W, h], el, hit);
        self.height = y + h;
    }
    /// The name of a group of rows.
    fn label(&mut self, gap: f32, name: &'static str) {
        self.add(gap, 20.0, El::Label(name), None);
        self.height += UNDER - GAP;
    }
    fn row(&mut self, mark: Mark, name: impl Into<String>, value: impl Into<String>, hit: Hit) {
        self.add(GAP, ROW, El::Row { mark, name: name.into(), value: value.into(), middle: false }, Some(hit));
    }
    /// One that stands for itself, its word in the middle.
    fn alone(&mut self, name: &str, hit: Hit) {
        self.add(APART, ROW, El::Row { mark: Mark::None, name: name.into(), value: String::new(), middle: true }, Some(hit));
    }
    /// Figures side by side, all as wide.
    fn figures(&mut self, gap: f32, all: Vec<(String, &'static str)>) {
        if all.is_empty() {
            return;
        }
        let (y, w) = (self.height + gap, W / all.len() as f32);
        for (n, (figure, word)) in all.into_iter().enumerate() {
            self.put([X + w * n as f32, y, w, 58.0], El::Figure(figure, word), None);
        }
        self.height = y + 58.0;
    }
    /// The battery, `share` of it black, and what there is to say of it.
    fn level(&mut self, share: f32, name: String, line: String) {
        let [w, h] = LEVEL;
        // (whole pixels, so that its end is sharp)
        let full = snap((w - CAP) * share);
        self.put([(360.0 - w) / 2.0, self.height + 34.0, w, h], El::Level { full }, None);
        self.height += 34.0 + h;
        self.add(26.0, if line.is_empty() { 30.0 } else { 50.0 }, El::Head(name, line), None);
    }
    /// How far the shape on this page is black.
    pub fn full(&self) -> Option<f32> {
        self.put.iter().find_map(|q| if let El::Level { full } = q.el { Some(full) } else { None })
    }
    /// The one key of a page, at the foot of the glass: the page ends over it.
    fn key(&mut self, word: &'static str, hers: bool, hit: Hit) {
        self.key_with(word, hers, "", hit);
    }
    fn key_with(&mut self, word: &'static str, hers: bool, icon: &'static str, hit: Hit) {
        self.foot = Some(Foot { word, hers, icon, hit });
        self.height = (self.height + OVER_KEY + 800.0 - KEY[1]).max(800.0);
    }
    pub fn max(&self) -> f32 {
        (self.height - 800.0).max(0.0)
    }
    /// What lies under (x, y) while the page is scrolled by `off`, and whether it scrolls.
    pub fn at(&self, x: f32, y: f32, off: f32) -> Option<(Hit, bool)> {
        if let Some(shop) = &self.shop {
            return shop.at(x, y, off);
        }
        let within = |[px, py, w, h]: [f32; 4]| (px..px + w).contains(&x) && (py..py + h).contains(&(y + off));
        self.put.iter().rev().find(|q| q.hit.is_some() && within(q.at)).and_then(|q| Some((q.hit.clone()?, true)))
    }
    /// Where on the glass something stands that does `hit`, the page scrolled by `off`.
    pub fn place(&self, f: &Typography, hit: &Hit, off: f32) -> Option<[f32; 4]> {
        match &self.shop {
            Some(shop) => shop.place(f, hit, off).map(|p| p.0),
            None => self.find(hit).map(|q| [q.at[0], q.at[1] - off, q.at[2], q.at[3]]),
        }
    }
    /// Where on the page something stands that does `hit`.
    pub fn find(&self, hit: &Hit) -> Option<&Put> {
        self.put.iter().find(|q| q.hit.as_ref() == Some(hit))
    }
}

/// A page of the App Store's kind, as a page of these.
fn shop(page: page::Page<Act, ()>, does: Vec<(Act, Hit)>) -> Page {
    let does = does.into_iter().chain([(Act::Back, Hit::Back)]).collect();
    Page { height: page.height, shop: Some(Rc::new(Shop { page, does })), ..Page::default() }
}

/// What the key says that brings another version; empty: nobody can.
fn takes(way: &Way) -> &'static str {
    match way {
        Way::None => "",
        Way::Violet | Way::Store { newer: false, .. } => "Go back to this",
        Way::Store { newer: true, .. } => "Update",
    }
}

fn sign(name: &str) -> Mark {
    Mark::Sign(name.into())
}

/// What Violet does, and how far it is.
pub fn does(f: &Facts) -> (String, String) {
    let one = |word: &str| (word.to_string(), String::new());
    match &f.does {
        Does::Makes(b) => (format!("Making {}", b.title), how_far(b)),
        Does::Listens => one("Listening"),
        Does::Thinks => one("Thinking"),
        Does::Speaks => one("Speaking"),
        Does::Idle if f.mac.here => one("Ready"),
        Does::Idle => one("Not in reach"),
        Does::NoMac => ("No Mac".into(), "Violet builds on your Mac".into()),
    }
}
/// What Violet makes now, as a line: "64%", or where it is.
fn how_far(build: &Build) -> String {
    match (build.stage, build.share) {
        (Stage::Building, Some(p)) => format!("{p}%"),
        (Stage::Building, None) => "On your Mac".into(),
        (Stage::Queued, _) => "Waits its turn".into(),
        (Stage::Ready | Stage::Installing, _) => "Comes to your phone".into(),
        (Stage::Waiting, _) => "Waits for your Mac".into(),
        (Stage::Installed, _) => "Ready".into(),
    }
}
/// What the Mac is called.
fn mac_name(f: &Facts) -> String {
    if f.mac.paired && !f.mac.name.is_empty() { f.mac.name.clone() } else { "Mac".into() }
}
/// The charge and how long that lasts, or how long until it is full.
fn charge(c: &phone::Charge) -> Option<String> {
    let percent = c.percent?;
    Some(match (c.left(), c.until_full()) {
        (Some(left), _) => format!("{percent}%, about {}", phone::hours(left)),
        (_, Some(until)) => format!("{percent}%, full in {}", phone::hours(until)),
        _ if c.full() => format!("{percent}%, full"),
        _ if c.charging() => format!("{percent}%, charging"),
        _ => format!("{percent}%"),
    })
}

pub fn first(f: &Facts) -> Page {
    let mut p = Page { name: "My Violet".into(), ..Page::default() };
    p.put([X, RING_TOP, W, SAYS_Y + 52.0], El::Violet, Some(Hit::From("ring", Scr::Mac)));
    p.height = RING_TOP + SAYS_Y + 52.0;
    p.label(APART, "Mine");
    p.row(sign("four"), "Made by me", count(f.made.len(), "app"), Hit::Open(Scr::Apps(0)));
    p.row(sign("look"), "Changed", count(f.changed.len(), "thing"), Hit::Open(Scr::Apps(1)));
    p.row(sign("time"), "Time Machine", f.since(f.system), Hit::Time);
    p.label(APART, "Phone");
    p.row(sign("letters"), "Name", phone_is(f), Hit::Open(Scr::Phone));
    if let Some(charge) = charge(&f.charge) {
        p.row(sign("battery"), "Battery", charge, Hit::Open(Scr::Battery));
    }
    if let Some(room) = &f.room {
        p.row(sign("drive"), "Storage", format!("{} used", phone::size(room.used())), Hit::Open(Scr::Storage));
    }
    p.row(sign("system"), "Software", f.software.clone(), Hit::Settings("updates"));
    p.label(APART, "Violet");
    let state = match (f.mac.paired, f.mac.here) {
        (true, true) => "Connected",
        (true, false) => "Not in reach",
        _ => "Not connected",
    };
    p.row(sign("laptop"), mac_name(f), state, Hit::Open(Scr::Mac));
    if f.mac.paired && !f.mac.model.is_empty() {
        p.row(sign("model"), "Model", f.mac.model.clone(), Hit::From("model", Scr::Mac));
    }
    p.height += 40.0;
    p
}

pub fn apps(f: &Facts) -> Page {
    let mut p = Page { name: "Your apps".into(), height: TOP, ..Page::default() };
    let makes = if let Does::Makes(build) = &f.does { Some(build) } else { None };
    if makes.is_none() && f.made.is_empty() && f.changed.is_empty() {
        p.put([X, 340.0, W, 64.0], El::Nothing("Nothing made yet", "Tell Violet what you need, and she makes it."), None);
        p.key("Make something", true, Hit::Violet);
        return p;
    }
    // (a group with nothing in it is none)
    let mut gap = 0.0;
    if makes.is_some() || !f.made.is_empty() {
        p.label(gap, "Made by me");
        if let Some(build) = makes {
            p.row(Mark::Made, build.title.clone(), how_far(build), Hit::Violet);
        }
        gap = APART;
    }
    for (n, all) in [&f.made, &f.changed].into_iter().enumerate() {
        if n == 1 && !all.is_empty() {
            p.label(gap, "Changed");
        }
        for t in all {
            let hit = if t.change { Hit::Changes(t.id.clone()) } else { Hit::Open(Scr::App(t.id.clone())) };
            // (an app has the sign that Home has for it)
            p.row(Mark::Sign(t.sign.clone()), t.name.clone(), at_its_end(f, t, n == 0), hit);
        }
    }
    p.height += 40.0;
    p
}
/// What stands at the end of its row: when something was done with it last, that is it was open (of one's `own`) or it changed; else how often it was
/// fetched; else how large it is. One of these is known of every app.
fn at_its_end(f: &Facts, t: &Thing, own: bool) -> String {
    let day = if own { f.day(f.there(t)) } else { f.when(t.last) };
    if !day.is_empty() {
        return day;
    }
    match f.out(&t.id).map_or(0, |o| o.downloads) {
        0 => f.size(&t.id).map_or_else(String::new, phone::size),
        n => fetched(n),
    }
}
fn fetched(n: u64) -> String {
    format!("{} {}", many(n), if n == 1 { "download" } else { "downloads" })
}
/// How far that page is scrolled to begin with its second group.
pub fn apps_at(p: &Page, group: usize) -> f32 {
    let label = p.put.iter().find(|q| q.el == El::Label("Changed")).filter(|_| group == 1);
    label.map_or(0.0, |q| (q.at[1] - TOP).clamp(0.0, p.max()))
}

/// Whose an app is.
fn whose(f: &Facts, id: &str) -> &'static str {
    let one_of = |all: &[Thing]| all.iter().any(|t| t.id == id && !t.change);
    match f.installed.contains(id) {
        false => "Not on this phone",
        _ if one_of(&f.made) => "Made by me",
        _ if one_of(&f.changed) => "Changed by me",
        _ if one_of(&f.others) => "From the App Store",
        _ => "On this phone",
    }
}
/// It is as the App Store brought it: somebody else made it, and has it there.
pub fn from_store(f: &Facts, id: &str) -> bool {
    matches!(whose(f, id), "From the App Store" | "Changed by me")
}
fn versions(f: &Facts, id: &str) -> Vec<Version> {
    f.thing(id).map_or_else(Vec::new, |t| f.versions(t))
}
/// The word the picture of the version goes by that is here. (One the phone knows nothing of has a look all the same.)
pub fn here(f: &Facts, id: &str) -> Option<String> {
    let all = versions(f, id);
    if all.is_empty() { Some("t0".into()) } else { all.into_iter().find(|v| v.here)?.look }
}

/// What there is to say of an app. `seen`: there is a picture of how it looks; `typed`: its name is written at its head just now (draw.rs `name`).
fn product(t: &Typography, f: &Facts, id: &str, seen: bool, typed: bool) -> (Product, Vec<(Act, Hit)>) {
    let (all, thing) = (versions(f, id), f.thing(id));
    let one = |n: u64, word: &str, act: Option<Act>| (many(n), format!("{word}{}", if n == 1 { "" } else { "s" }), act);
    // (of a long row of builds the phone knows how many there were, and which the last ones are)
    let count = match all.iter().filter(|v| v.got.is_some()).count() {
        0 => thing.map_or(0, |t| t.versions as usize).max(all.len()),
        out => out,
    };
    // (one alone that nobody has ever fetched is no row of versions)
    let tells = all.len() > 1 || all.iter().any(|v| v.got.is_some());
    let past = |from| tells.then_some(Act::Versions(from));
    let mut figures = Vec::new();
    figures.extend(f.out(id).map(|o| one(o.stars, "star", None)));
    figures.extend(f.downloads(id).map(|n| one(n, "download", past(From::Downloads))));
    if tells {
        figures.push(one(count as u64, "version", past(From::Count)));
    }
    // the black key: the newest that came out takes the place of the word that opens it
    let newer = all.first().filter(|v| matches!(v.way, Way::Store { newer: true, .. }));
    let (says, key) = match newer {
        Some(v) => (Says::icon("Update", "get"), Hit::Take(id.into(), v.name.clone())),
        None => (Says::word("Open"), Hit::Start(id.into())),
    };
    let mut facts = Vec::new();
    if let Some(size) = f.size(id) {
        facts.push(Fact::new("Size", phone::exact(size)));
    }
    if let Some(v) = all.iter().find(|v| v.here).filter(|_| tells) {
        facts.push(Fact::new("Version", v.name.strip_prefix("Version ").map_or_else(|| if v.name == HERE { self::count(count, "version") } else { v.name.clone() }, String::from)).leads(Act::Versions(From::Row)));
    }
    // (its place is there from the start: how much that is the phone says a moment later)
    facts.push(Fact::new("Saved data", f.keeps(id).map_or(String::new(), |n| if n == 0 { "Nothing yet".into() } else { phone::exact(n) })));
    let made = thing.filter(|t| t.first > 0 && whose(f, id) == "Made by me").map(|t| on(&f.when(t.first)));
    let line = Some(f.what(id).to_string()).filter(|w| !w.is_empty()).or(made).unwrap_or_else(|| whose(f, id).into());
    let text = f.text(id);
    let it = Product {
        name: if typed { String::new() } else { f.title(id) },
        pic: here(f, id).unwrap_or_default(),
        sign: if seen { String::new() } else { f.sign(id) },
        looks: true,
        figures,
        key: Some((Arrival::new(&Goal::Key(says)), true)),
        rest: true,
        // (what the line at its head says already is not said again)
        text: if text.trim_end_matches('.') == sp::short(t, &line, product::LINE_W) { String::new() } else { text.into() },
        line,
        modded: true,
        facts,
        ..Product::default()
    };
    let id = || id.to_string();
    (it, vec![(Act::Look, Hit::Phone(id())), (Act::Key, key), (Act::Rest, Hit::Rest(id())), (Act::Versions(From::Row), Hit::Open(Scr::Versions(id()))), (Act::Versions(From::Downloads), Hit::From("downloads", Scr::Versions(id()))), (Act::Versions(From::Count), Hit::From("versions", Scr::Versions(id()))), (Act::Mod, Hit::Mod(id()))])
}
/// "Made today", "Made on Saturday", "Made on 18 December".
fn on(when: &str) -> String {
    let at = if matches!(when, "Today" | "Yesterday") { "" } else { "on " };
    format!("Made {at}{}", lower(when))
}

/// An app: its phone, what is known of it, and the one black key, which opens it or brings the newest version of it.
pub fn app(t: &Typography, f: &Facts, id: &str, seen: bool, typed: bool) -> Page {
    if !f.installed.contains(id) {
        return Page { name: f.title(id), line: whose(f, id).into(), height: 800.0, ..Page::default() };
    }
    let (it, does) = product(t, f, id, seen, typed);
    shop(product::page(t, it, &|act| act), does)
}
/// What there is to say of its versions.
pub fn past(f: &Facts, id: &str) -> Versions {
    let row = |v: &Version| {
        // (one that came after the last of those that are out has no number of its own)
        let (name, day) = if v.name.starts_with("Newer") { (HERE.into(), v.name.clone()) } else { (v.name.clone(), f.when(v.at)) };
        versions::Version { name, day, got: v.got.map_or(String::new(), many), here: v.here, news: v.news.clone(), key: takes(&v.way) }
    };
    let mut rows: Vec<_> = versions(f, id).iter().map(row).collect();
    let all = f.downloads(id).filter(|n| *n > 0).map(|n| (many(n), format!("download{}{}", if n == 1 { "" } else { "s" }, f.lately(id).map_or(String::new(), |l| format!(", {l}")))));
    // (nobody has counted one: then the rows say nothing of it either)
    if all.is_none() {
        rows.iter_mut().for_each(|r| r.got.clear());
    }
    Versions { app: f.title(id), all, rows, notes: Vec::new() }
}
/// The page of those. `open`: which of its rows is open.
pub fn versions_of(t: &Typography, f: &Facts, id: &str, open: &Opens) -> Page {
    let (it, all) = (past(f, id), versions(f, id));
    let does = all.iter().enumerate().flat_map(|(n, v)| [(Act::Row(n as u8), Hit::Row(n as u8)), (Act::Take(n as u8), Hit::Take(id.into(), v.name.clone()))]).collect();
    shop(versions::page(t, &it, open, &|act| act), does)
}

/// What the phone is called, in a row.
fn phone_is(f: &Facts) -> &str {
    if f.name.is_empty() { "None yet" } else { &f.name }
}
/// The page that is typed on: it comes with the keys, and goes with them.
pub fn naming(f: &Facts) -> Page {
    let mut p = Page { name: "This phone".into(), height: TOP - GAP, ..Page::default() };
    p.row(Mark::None, "Name", phone_is(f), Hit::PhoneName);
    p
}

pub fn mac(f: &Facts) -> Page {
    let mut p = Page { name: "Violet".into(), height: TOP, ..Page::default() };
    p.add(0.0, 178.0, El::Pair, None);
    let line = match (f.mac.paired, f.mac.here, f.mac.since.map(|t| f.when(t))) {
        (false, ..) => "Violet builds on your Mac".into(),
        (_, false, _) => "Not in reach".into(),
        (.., Some(since)) if !since.is_empty() => format!("Connected since {}", lower(&since)),
        _ => "Connected".into(),
    };
    p.add(0.0, 52.0, El::Head(if f.mac.paired { mac_name(f) } else { "No Mac".into() }, line), None);
    if !f.mac.paired {
        p.key("Connect your Mac", false, Hit::Pair);
        return p;
    }
    let (made, changed, seconds) = f.with_her;
    if made + changed > 0 || seconds >= 60 {
        // (all three are of the last seven days: the last word says it for them)
        p.figures(22.0, vec![(made.to_string(), "made"), (changed.to_string(), "changed"), (about(seconds.into()), "this week")]);
    }
    p.label(APART, "Model");
    p.row(Mark::None, if f.mac.model.is_empty() { "On your Mac" } else { &f.mac.model }, "Change", Hit::Model);
    p.label(APART, "Violet may");
    p.row(Mark::None, "See the screen", f.mac.sees.map_or("", |may| if may { "Always" } else { "Asks each time" }), Hit::Settings("agent"));
    p.row(Mark::None, "Use the microphone", "", Hit::Settings("permissions"));
    p.alone("Unpair", Hit::Unpair);
    p.height += 16.0;
    p
}
/// How full the battery is and how long that lasts, and what the phone was used for (411).
pub fn battery(f: &Facts) -> Page {
    let mut p = Page { name: "Battery".into(), height: TOP, ..Page::default() };
    let c = &f.charge;
    let Some(percent) = c.percent else { return p };
    let line = match c.left() {
        Some(left) => format!("About {} left", phone::hours(left)),
        _ if c.full() => "Full".into(),
        _ if c.charging() => "Charging".into(),
        _ => String::new(),
    };
    p.level(f32::from(percent) / 100.0, format!("{percent}%"), line);
    let short = |hours: f32| phone::hours(hours).replace("an hour", "1 h").replace("hours", "h").replace("minutes", "min");
    let time = c.left().map(|left| (short(left), "left")).or_else(|| Some((short(c.until_full()?), "until full")));
    // (without a clock nobody knows which day it is)
    let used = Some(f.all_used()).filter(|s| *s >= 60 && f.today > 0);
    p.figures(24.0, [time, used.map(|s| (about(s), "used today")), f.went.map(|n| (format!("{n}%"), "since morning"))].into_iter().flatten().collect());
    let mut rows = f.used.iter().filter(|a| a.much >= 60).peekable();
    if rows.peek().is_some() {
        p.label(APART, if f.today > 0 { "Used today" } else { "Used since it started" });
    }
    for a in rows {
        let mark = if a.id == "agent" { Mark::Ring } else { Mark::Sign(a.sign.clone()) };
        p.row(mark, a.name.clone(), span(a.much), Hit::Start(a.id.clone()));
    }
    p.height += 40.0;
    p
}

/// What is used (573): how much, large, and of how much right under it; then what it is made of, the largest first, so that the rows are the
/// figure. (The owner, 26 December, of the page that said what is free: "the text on top is misleading, because it should show how much is
/// used, not free".) What each app keeps in its files nobody tells an app: all of that together is a row.
pub fn storage(f: &Facts) -> Page {
    let mut p = Page { name: "Storage".into(), height: TOP, ..Page::default() };
    let Some(r) = &f.room else { return p };
    // (where every page has its figure, and what it counts under it in the quiet ink)
    p.add(0.0, 64.0, El::Big(phone::size(r.used())), None);
    p.add(4.0, 20.0, El::Say(format!("used of {}, {} free", phone::size(r.all()), phone::size(r.free()))), None);
    p.height = violet::faceplate::studio::FIGURE_END - GAP;

    // (one more than there is room for has a row of its own as well: it would share that with nobody)
    let own = if f.sizes.len() > LARGEST + 1 { LARGEST } else { f.sizes.len() };
    let mut rows: Vec<(u64, String, String, Hit)> = f.sizes[..own].iter().map(|a| (a.much, a.sign.clone(), a.name.clone(), Hit::Open(Scr::App(a.id.clone())))).collect();
    let more = &f.sizes[own..];
    if !more.is_empty() {
        rows.push((more.iter().map(|a| a.much).sum(), "four".into(), format!("{} more apps", more.len()), Hit::Settings("apps")));
    }
    rows.extend(f.packages.iter().map(|(name, much)| (*much, "myviolet".into(), name.clone(), Hit::Settings("apps"))));
    rows.push((r.files - r.files_free, "sheet".into(), "Files".into(), Hit::Settings("storage")));
    rows.push((r.system, "system".into(), "System".into(), Hit::Settings("updates")));
    // (what the place of the apps takes for itself is so little that nobody sees it; if it is more, it is said)
    let known: u64 = rows.iter().map(|q| q.0).sum();
    if r.used() > known + r.used() / 100 {
        rows.push((r.used() - known, "four".into(), "Other".into(), Hit::Settings("apps")));
    }
    rows.sort_by_key(|q| std::cmp::Reverse(q.0));
    for (much, mark, name, hit) in rows.into_iter().filter(|q| q.0 > 0) {
        p.row(Mark::Sign(mark), name, phone::exact(much), hit);
    }
    p.height += 40.0;
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts::{tests::sources, Sources};

    /// What stands on a page, a part or a row each, with where it begins.
    fn rows(p: &Page) -> Vec<String> {
        let one = |q: &Put| {
            let what = match &q.el {
                El::Label(name) => name.to_string(),
                El::Row { name, value, .. } => format!("{name}: {value}"),
                _ => return None,
            };
            Some(format!("{} {what}", q.at[1]))
        };
        p.put.iter().filter_map(one).chain(p.shop.iter().flat_map(|s| parts(&s.page))).collect()
    }
    /// The same of a page of the App Store's kind.
    fn parts(p: &page::Page<Act, ()>) -> Vec<String> {
        use page::El;
        let one = |q: &page::Put<Act, ()>| {
            let what = match &q.el {
                El::Title(s) | El::Sub(s) | El::Centre(s, _) => s.clone(),
                El::Phone { pic, sign, .. } => if sign.is_empty() { format!("looks {pic}") } else { format!("sign {sign}") },
                El::Figure(n, word) => format!("{n} {word}"),
                El::Arrival(key, _) => format!("({})", key.says().word),
                El::Key { says, .. } => format!("({})", says.word),
                El::Text(lines, _) => lines.join(" "),
                El::Line { name, value, leads } => format!("{name}: {value}{}", if *leads { " >" } else { "" }),
                El::Big(n, _) => n.clone(),
                El::Version(r) => format!("{}{}, {}, {}{}", r.name, if r.here { " *" } else { "" }, r.day, r.got, if r.there > 0.0 { format!(", {}", r.news.join(" ")) } else { String::new() }),
                El::Bring(key) => format!("({})", key.word),
                _ => "?".into(),
            };
            format!("{} {what}", q.y)
        };
        p.put.iter().map(one).collect()
    }
    /// The same without where it begins.
    fn says(p: &Page) -> Vec<String> {
        rows(p).into_iter().map(|r| r.split_once(' ').unwrap().1.to_string()).collect()
    }
    /// How wide a word is depends on what the phone wears, and the tests beside these change that.
    fn held() -> std::sync::MutexGuard<'static, ()> {
        crate::tests::held(crate::tests::Worn::Light)
    }
    fn app(f: &Facts, id: &str) -> Page {
        super::app(&Typography::load(), f, id, false, false)
    }
    /// The versions of an app on their page, as one comes to it.
    fn past(f: &Facts, id: &str) -> Vec<String> {
        says(&versions_of(&Typography::load(), f, id, &Opens::default()))
    }

    /// Her ring in the middle, and three groups of rows (381).
    #[test]
    fn the_first_page_stands_as_the_canvas_has_it() {
        let f = Facts::of(&sources());
        let p = first(&f);
        assert_eq!((p.name.as_str(), p.put[0].at, does(&f)), ("My Violet", [8.0, 88.0, 344.0, 212.0], ("Making Tide Table".into(), "64%".into())));
        assert_eq!(
            rows(&p)[..11],
            ["332 Mine", "364 Made by me: 3 apps", "432 Changed: 3 things", "500 Time Machine: Today, 13:02", "596 Phone", "628 Name: Moto G", "696 Battery: 62%, about 9 hours", "764 Storage: 26 GB used", "832 Software: ", "928 Violet", "960 MacBook Pro: Connected"]
        );
        assert_eq!((rows(&p)[11].as_str(), p.height), ("1028 Model: GPT-6.2 Sol", 1132.0));
        // three things lead to the page about her and her Mac, and are told apart
        let leads = |y: f32| p.at(100.0, y, 0.0).map(|h| h.0);
        assert_eq!([leads(160.0), leads(990.0), leads(1050.0)], [Some(Hit::From("ring", Scr::Mac)), Some(Hit::Open(Scr::Mac)), Some(Hit::From("model", Scr::Mac))]);
        assert_eq!(p.at(100.0, 850.0, 200.0), Some((Hit::From("model", Scr::Mac), true)));
        // the name of the phone has a page of its own
        assert_eq!((leads(650.0), rows(&naming(&f)), naming(&f).name), (Some(Hit::Open(Scr::Phone)), vec!["112 Name: Moto G".to_string()], "This phone".into()));
    }

    #[test]
    fn a_page_shows_only_what_is_known() {
        let _held = held();
        let f = Facts::of(&Sources { ui: "0|unpaired|0".into(), storage: sources().storage, ..Sources::default() });
        assert_eq!(rows(&first(&f)), ["332 Mine", "364 Made by me: None", "432 Changed: None", "500 Time Machine: ", "596 Phone", "628 Name: None yet", "696 Storage: 26 GB used", "764 Software: ", "860 Violet", "892 Mac: Not connected"]);
        assert_eq!(does(&f), ("No Mac".into(), "Violet builds on your Mac".into()));
        assert!(matches!(&apps(&f).put[..], [Put { el: El::Nothing("Nothing made yet", _), .. }]));
        let key = |p: &Page| p.foot.as_ref().map(|k| (k.word, k.hers, k.hit.clone()));
        assert_eq!([key(&apps(&f)), key(&mac(&f)), key(&app(&f, "gone")), key(&first(&f))], [Some(("Make something", true, Hit::Violet)), Some(("Connect your Mac", false, Hit::Pair)), None, None]);
        assert!(mac(&f).find(&Hit::Unpair).is_none() && app(&f, "gone").put.is_empty() && app(&f, "gone").shop.is_none());
        let says = |power: &str| charge(&phone::Charge::parse(power));
        assert_eq!([says("battery=80 charge=charging charge_ma=1000"), says("battery=80 charge=charging"), says("battery=100 charge=full"), says("battery=62"), says("error")], [Some("80%, full in 2 hours".into()), Some("80%, charging".into()), Some("100%, full".into()), Some("62%".into()), None]);
        // her Mac is away
        assert_eq!(does(&Facts::of(&Sources { mac: "MacBook~Pro|0".into(), build: "-".into(), ..sources() })).0, "Not in reach");
    }

    /// The same rows for what was made, what is being made first, and under it what was changed (410).
    #[test]
    fn what_was_made_and_what_was_changed_stand_on_one_page() {
        let f = Facts::of(&sources());
        let p = apps(&f);
        assert_eq!(rows(&p), ["112 Made by me", "144 Tide Table: 64%", "212 Dead West: Today", "280 Sunslip: Today", "348 The Score: 2 December", "444 Changed", "476 Wider gaps: Today", "544 Quieter keys: Wednesday", "612 Mulholland: Tuesday"]);
        assert!(p.put.iter().all(|q| matches!(q.el, El::Label(_)) || q.at[3] == ROW));
        assert_eq!((apps_at(&p, 0), apps_at(&p, 1)), (0.0, 0.0), "all of it is seen at once");
        // only what is there has a name over it, and a long page begins with what was asked for
        let mut f = f;
        (f.made, f.does) = (Vec::new(), Does::Idle);
        assert_eq!(rows(&apps(&f))[0], "112 Changed");
        f.made = vec![f.changed[2].clone(); 12];
        assert_eq!((apps_at(&apps(&f), 1), apps(&f).max()), (460.0, 460.0), "as far as it goes");
    }

    /// The owner's phone knows no day of the nine apps on it: something is known of each all the same. And the version that is here has the number it
    /// has in the store, where anybody knows it.
    #[test]
    fn no_row_is_empty_and_no_version_is_called_the_first_that_is_not() {
        let _held = held();
        let told = |more: &str| {
            Facts::of(&Sources {
                diary: "today 20812 1798203720\nd 20812 crier:900\n".into(),
                installed: "scanner\t21000000\tScanner\npluck\t300000\tPluck\ncrier\t5000000\tCrier\nlone\t412000\tLone\n".into(),
                mine: format!("fp.mine.scanner=scan\nfp.mine.scanner.out=23|1|0\nfp.mine.scanner.by=1.0.0:17,2.0.0:6\nfp.mine.pluck=pluck\nfp.mine.pluck.out=1|0|0\nfp.mine.pluck.by=1.0:1\nfp.mine.crier=x\nfp.mine.lone=x\n{more}"),
                ..Sources::default()
            })
        };
        assert_eq!(rows(&apps(&told(""))), ["112 Made by me", "144 Crier: Today", "212 Lone: 412 KB", "280 Pluck: 1 download", "348 Scanner: 23 downloads"]);
        // on their page each has its row; which one is here, and whether there is a newer one, only where somebody knows
        let versions = |more: &str, id: &str| past(&told(more), id)[2..].to_vec();
        assert_eq!(versions("fp.mine.scanner.is=2.0.0\n", "scanner"), ["23", "downloads", "Version 2.0.0 *, , 6", "Version 1.0.0, , 17"]);
        assert_eq!(versions("fp.mine.scanner.is=2.0.0+\n", "scanner")[2], "On this phone *, Newer than 2.0.0, ");
        assert_eq!((versions("", "scanner")[2].as_str(), versions("", "pluck")), ("On this phone *, , ", vec!["1".to_string(), "download".into(), "Version 1.0 *, , 1".into()]), "one of two, and nobody knows which");
        assert_eq!(says(&app(&told("fp.mine.scanner.is=2.0.0+\n"), "scanner"))[9..11], ["Version: Newer than 2.0.0 >", "Saved data: "]);
        // one alone of which nothing is known says nothing
        assert_eq!(says(&app(&told(""), "lone")), ["Lone", "Made by me", "sign app:lone:letter/L", "(Open)", "Information", "Size: 412 KB", "Saved data: ", "(Mod with Violet)"]);
    }

    /// (The owner, 27 December, late: "I want that one to look like the App Store's detail page of an app".) The same parts at the same places as there: its name and one line, the phone, the figures, the one black key,
    /// what is said of it, and in rows what else is known. The rest is behind the round key.
    #[test]
    fn an_app_has_the_page_it_has_in_the_app_store() {
        let _held = held();
        let known = sources().known.replace("app\tmoonlander\t2026-12-20", "app\tmoonlander\t2026-12-20\tSteer through red canyons\ntext\tFly low and fast over the red sand.\nlate\t20812\t98 in the last 7 days");
        let f = Facts::of(&Sources { known, keeps: std::collections::HashMap::from([("moonlander".to_string(), 1_234_567)]), ..sources() });
        let p = super::app(&Typography::load(), &f, "moonlander", true, false);
        assert_eq!(rows(&p), [
            "55 Sunslip", "77 Steer through red canyons", "110 looks 0.5", "534 12 stars", "534 1,204 downloads", "534 3 versions", "604 (Open)", "687 Fly low and fast over the red sand.",
            "739 Information", "771 Size: 11.2 MB", "839 Version: 0.5 >", "907 Saved data: 1.2 MB", "1003 (Mod with Violet)",
        ]);
        // what each does: the round keys stay where they are, everything else goes with the page
        let id = || "moonlander".to_string();
        let on = |x: f32, y: f32, off: f32| p.at(x, y, off);
        assert_eq!([on(34.0, 66.0, 90.0), on(326.0, 66.0, 90.0)], [Some((Hit::Back, false)), Some((Hit::Rest(id()), false))]);
        assert_eq!([on(180.0, 300.0, 0.0), on(180.0, 640.0, 0.0), on(60.0, 560.0, 0.0), on(180.0, 560.0, 0.0), on(300.0, 560.0, 0.0)], [Some((Hit::Phone(id()), true)), Some((Hit::Start(id()), true)), None, Some((Hit::From("downloads", Scr::Versions(id())), true)), Some((Hit::From("versions", Scr::Versions(id())), true))]);
        assert_eq!([on(60.0, 500.0, 300.0), on(60.0, 570.0, 300.0), on(60.0, 650.0, 300.0), on(60.0, 730.0, 300.0)], [None, Some((Hit::Open(Scr::Versions(id())), true)), None, Some((Hit::Mod(id()), true))]);
        // its name is written at its head: nothing else stands there meanwhile
        assert_eq!(rows(&super::app(&Typography::load(), &f, "moonlander", true, true))[..2], ["55 ", "77 Steer through red canyons"]);
        // its versions: all downloads, and what came lately, as long as that is true
        assert_eq!(past(&f, "moonlander"), ["Versions", "Sunslip", "1,204", "downloads, 98 in the last 7 days", "Version 0.5 *, Monday, 803, The glider leans into its turns, and its shadow runs along under it.", "Version 0.4, Monday, 221", "Version 0.3, Sunday, 180"]);
        let late = Facts::of(&Sources { known: sources().known.replace("\t2026-12-20\n", "\t2026-12-20\t\nlate\t20811\t98 in the last 7 days\n"), ..sources() });
        assert_eq!(past(&late, "moonlander")[3], "downloads");
    }

    /// There is a newer one in the store: the black key says Update, in the place of Open, and the page says it nowhere else. And so it is of an app that somebody else made.
    #[test]
    fn an_update_takes_the_place_of_open() {
        let _held = held();
        let old = Facts::of(&Sources { mine: sources().mine.replace("is=0.5", "is=0.4"), ..sources() });
        let (now, p) = (app(&Facts::of(&sources()), "moonlander"), app(&old, "moonlander"));
        let put = |p: &Page| rows(p).into_iter().filter(|r| !r.contains("Version: ")).map(|r| r.replace("(Update)", "(Open)")).collect::<Vec<_>>();
        assert_eq!((put(&p), says(&p).iter().filter(|w| w.contains("pdate")).count()), (put(&now), 1));
        assert_eq!(p.at(180.0, 640.0, 0.0), Some((Hit::Take("moonlander".into(), "Version 0.5".into()), true)));
        let theirs = Sources { known: sources().known + "app\tlake\t2026-12-09\tRipples\nis\t2.0\nrelease\t2.1\t1798117320\t40\t1\tIt is deeper.\nrelease\t2.0\t1797426120\t9\t1\t\n", ..sources() };
        let p = app(&Facts::of(&theirs), "lake");
        assert_eq!(says(&p)[..6], ["Lake", "Ripples", "sign app:lake:letter/L", "49 downloads", "2 versions", "(Update)"]);
        assert_eq!(p.at(180.0, 640.0, 0.0), Some((Hit::Take("lake".into(), "Version 2.1".into()), true)));
    }

    /// Each version that can be had has the key that brings it in its row, which is there once the row is open.
    #[test]
    fn a_version_has_its_way_back_in_its_row() {
        let _held = held();
        let t = Typography::load();
        let opened = |s: Sources, id: &str, n: usize| {
            let f = Facts::of(&s);
            let mut open = Opens::default();
            open.touch(&t, &super::past(&f, id), n, [0.0, 800.0], violet::frame::time(), true);
            let p = versions_of(&t, &f, id, &open);
            let key = p.shop.as_ref().unwrap().page.put.iter().find(|q| matches!(q.el, page::El::Bring(_))).map(|q| (q.x + 20.0, q.y + 20.0));
            (says(&p).into_iter().find(|w| w.starts_with('(')).unwrap_or_default(), key.and_then(|(x, y)| p.at(x, y, 0.0)).map(|h| h.0))
        };
        let take = |id: &str, name: &str| Some(Hit::Take(id.into(), name.into()));
        assert_eq!(past(&Facts::of(&sources()), "scorekeeper"), ["Versions", "The Score", "Version 3 *, 2 December, ", "Version 2, 1 December, ", "Version 1, 1 December, "], "nobody has fetched it anywhere");
        assert_eq!(opened(sources(), "scorekeeper", 1), ("(Go back to this)".into(), take("scorekeeper", "Version 2")));
        assert_eq!(opened(sources(), "moonlander", 1), ("(Go back to this)".into(), take("moonlander", "Version 0.4")));
        let old = Sources { mine: sources().mine.replace("is=0.5", "is=0.4"), ..sources() };
        assert_eq!([opened(old.clone(), "moonlander", 2), opened(old, "moonlander", 1)], [("(Go back to this)".into(), take("moonlander", "Version 0.3")), (String::new(), None)]);
        // nobody brings back what somebody else made and the store does not have
        assert_eq!(opened(sources(), "lake", 0), (String::new(), None));
        // of a long row of builds the phone knows the last ones, and how many there were
        let e: String = (0..12).map(|k| format!("e {} {} v tide\n", 1_797_000_000i64 + k * 86_400, if k == 0 { '+' } else { '*' })).collect();
        let many = Facts::of(&Sources { diary: format!("today 20812 1798203720\na tide v v 14 1797000000 {}\n{e}m 5\n", 1_797_000_000i64 + 11 * 86_400), installed: "tide\t1000\tTide\n".into(), ..Sources::default() });
        assert_eq!((past(&many, "tide").len(), says(&app(&many, "tide"))[3].as_str()), (14, "14 versions"));
    }

    /// One that was here before anybody looked, and one from the store: what is not known does not stand there.
    #[test]
    fn of_an_app_only_what_is_known_is_said() {
        let _held = held();
        let of = |s: &Sources, id: &str| says(&app(&Facts::of(s), id));
        let before = Sources { installed: "drive30\t21000000\tDrive 30\n".into(), diary: "today 20812 1798203720\n".into(), mine: "fp.mine.drive30=arcade\n".into(), ..Sources::default() };
        let bare = ["Drive 30", "Made by me", "sign app:drive30:letter/D", "(Open)", "Information", "Size: 21 MB", "Saved data: ", "(Mod with Violet)"];
        assert_eq!(of(&before, "drive30"), bare);
        // (nor how long somebody was at it, however long that is)
        let used = Sources { diary: "today 20812 1798203720\nd 20812 drive30:7200\nd 20803 drive30:600\n".into(), ..before.clone() };
        assert_eq!(of(&used, "drive30"), bare);
        // how much it keeps comes into its row as soon as the phone has said: nothing moves for it
        let keeps = |n: u64| rows(&app(&Facts::of(&Sources { keeps: std::collections::HashMap::from([("drive30".to_string(), n)]), ..before.clone() }), "drive30"));
        let none = rows(&app(&Facts::of(&before), "drive30"));
        assert_eq!((keeps(0)[6].as_str(), keeps(52_000)[6].as_str(), keeps(0)[7..].to_vec()), ("729 Saved data: Nothing yet", "729 Saved data: 52 KB", none[7..].to_vec()));
        assert_eq!(of(&sources(), "lake"), ["Lake", "From the App Store", "sign app:lake:letter/L", "(Open)", "Information", "Size: 900 KB", "Saved data: ", "(Mod with Violet)"]);
        // when it was made is said where nobody has said what it is
        assert_eq!([on("Today"), on("Saturday"), on("1 December")], ["Made today", "Made on Saturday", "Made on 1 December"]);
        let f = Facts::of(&sources());
        assert_eq!([whose(&f, "hypernova"), whose(&f, "lake"), whose(&f, "gone")], ["Changed by me", "From the App Store", "Not on this phone"]);
    }

    /// (386)
    #[test]
    fn violet_and_her_mac_stand_as_the_canvas_has_them() {
        let p = mac(&Facts::of(&sources()));
        assert_eq!(rows(&p), ["454 Model", "486 GPT-6.2 Sol: Change", "582 Violet may", "614 See the screen: Always", "682 Use the microphone: ", "778 Unpair: "]);
        assert_eq!((p.height, &p.put[1].el, p.put[1].at[1]), (858.0, &El::Head("MacBook Pro".into(), "Connected since Tuesday".into()), 290.0));
        assert_eq!(figures(&p), ["364 1 made at 65.33", "364 5 changed at 180.00", "364 1 h this week at 294.67"], "one in the middle, the others as far from it");
    }

    /// The figures of a page, each with where it begins and where its middle is.
    fn figures(p: &Page) -> Vec<String> {
        p.put.iter().filter_map(|q| if let El::Figure(n, word) = &q.el { Some(format!("{} {n} {word} at {:.2}", q.at[1], q.at[0] + q.at[2] / 2.0)) } else { None }).collect()
    }
    /// The solid shape, and what is said under it.
    fn solid(p: &Page) -> (El, f32, String, String) {
        let El::Head(name, line) = &p.put[1].el else { panic!("{:?}", p.put[1]) };
        assert_eq!((p.put[0].at, p.put[1].at[1]), ([78.0, 146.0, 204.0, 96.0], 268.0));
        (p.put[0].el.clone(), p.put[1].at[3], name.clone(), line.clone())
    }

    /// (411)
    #[test]
    fn the_battery_stands_as_the_canvas_has_it() {
        let p = battery(&Facts::of(&sources()));
        assert_eq!(solid(&p), (El::Level { full: 118.0 }, 50.0, "62%".into(), "About 9 hours left".into()));
        assert_eq!(figures(&p), ["342 9 h left at 65.33", "342 2 h used today at 180.00", "342 38% since morning at 294.67"]);
        assert_eq!(rows(&p), ["432 Used today", "464 Sunslip: 42 min", "532 Music: 31 min", "600 Violet: 20 min", "668 Messages: 18 min", "736 Notes: 9 min"], "a minute at least");
        assert_eq!((p.height, p.at(100.0, 546.0, 0.0).map(|h| h.0)), (840.0, Some(Hit::Start("music".into()))));
        // what is not known is left out, and the others share the width
        let of = |power: &str, diary: String| battery(&Facts::of(&Sources { power: power.into(), diary, ..sources() }));
        let cable = of("battery=80 charge=charging charge_ma=1000", sources().diary);
        assert_eq!((solid(&cable).3, figures(&cable)[0].as_str(), cable.full()), ("Charging".into(), "342 2 h until full at 65.33", Some(152.0)));
        let cable = of("battery=80 charge=charging", sources().diary);
        assert_eq!(figures(&cable), ["342 2 h used today at 94.00", "342 36% since morning at 266.00"]);
        let full = of("battery=100 charge=full", String::new());
        assert_eq!((solid(&full), full.put.len()), ((El::Level { full: 190.0 }, 50.0, "100%".into(), "Full".into()), 2));
        let bare = of("battery=5", "today 0 0\nd 0 music:1860 notes:30\n".into());
        assert_eq!((solid(&bare), figures(&bare).len()), ((El::Level { full: 9.5 }, 30.0, "5%".into(), String::new()), 0));
        assert_eq!(rows(&bare), ["330 Used since it started", "362 Music: 31 min"]);
        assert!(of("error", sources().diary).put.is_empty());
    }

    /// What is used, of how much, what is free; and under it what it is made of, the largest first (573).
    #[test]
    fn the_storage_says_what_is_used() {
        let p = storage(&Facts::of(&sources()));
        assert_eq!(p.put[..2].iter().map(|q| (q.at[1], q.el.clone())).collect::<Vec<_>>(), [(112.0, El::Big("26 GB".into())), (180.0, El::Say("used of 64 GB, 38 GB free".into()))]);
        assert_eq!(rows(&p), ["232 Files: 24.8 GB", "300 System: 1.2 GB", "368 Sunslip: 11.2 MB", "436 Dead West: 4.1 MB", "504 Mulholland: 2.3 MB", "572 Lake: 900 KB", "640 The Score: 412 KB", "708 Python: 400 KB"]);
        assert_eq!(p.at(100.0, 450.0, 0.0).map(|h| h.0), Some(Hit::Open(Scr::App("violetcity".into()))));
        // nothing is there but what the phone was made with, and a phone that does not say
        let bare = |storage: &str| super::storage(&Facts::of(&Sources { storage: storage.into(), installed: String::new(), ..sources() }));
        assert_eq!(rows(&bare("apps=10000000000 apps_free=10000000000 files=52000000000 files_free=51200000000")), ["232 Files: 800 MB"]);
        assert!(bare("error").put.is_empty());
    }

    /// Whatever is on the phone: the rows add up to the figure over them, as somebody would add them up.
    #[test]
    fn the_rows_of_the_storage_add_up_to_the_figure() {
        // (the owner's phone on 26 December, and one with more apps than have rows, and one where something else takes room)
        let phone = "apps=10000003072 apps_free=9915900000 files=45495857152 files_free=45494357152 system=201326592";
        let apps = "drive\t21300000\tMulholland Drive\nsmooth\t21100000\tMulholland Smooth\nhd\t20900000\tDrive HD\nwest\t12000000\tWest Fast\nscanner\t5400000\tScanner\nsynth\t900000\tSynth\nsketch\t800000\tSketch\ncrier\t800000\tCrier\npluck\t800000\tPluck\n";
        let of = |storage: &str, installed: &str| super::storage(&Facts::of(&Sources { storage: storage.into(), installed: installed.into(), ..sources() }));
        let p = of(phone, apps);
        assert_eq!((&p.put[0].el, &p.put[1].el), (&El::Big("287 MB".into()), &El::Say("used of 56 GB, 55 GB free".into())));
        assert_eq!(rows(&p).iter().map(|r| r.split_once(' ').unwrap().1).collect::<Vec<_>>(), ["System: 201.3 MB", "Mulholland Drive: 21.3 MB", "Mulholland Smooth: 21.1 MB", "Drive HD: 20.9 MB", "West Fast: 12 MB", "Scanner: 5.4 MB", "3 more apps: 2.4 MB", "Files: 1.5 MB", "Synth: 900 KB"]);
        for (storage, installed) in [(phone, apps), (phone, "drive\t21300000\tDrive\npython\t30000000\tPython\tpackage\n"), (phone, ""), (&sources().storage[..], &sources().installed[..])] {
            let p = of(storage, installed);
            let read = |text: &str| {
                let (n, unit) = text.split_once(' ').unwrap();
                n.parse::<f64>().unwrap() * match unit { "KB" => 1e3, "MB" => 1e6, _ => 1e9 }
            };
            let sum: f64 = p.put.iter().filter_map(|q| if let El::Row { value, .. } = &q.el { Some(read(value)) } else { None }).sum();
            let El::Big(figure) = &p.put[0].el else { panic!() };
            assert_eq!(&phone::size(sum.round() as u64), figure, "{:?}", rows(&p));
            let values: Vec<f64> = p.put.iter().filter_map(|q| if let El::Row { value, .. } = &q.el { Some(read(value)) } else { None }).collect();
            assert!(values.windows(2).all(|w| w[0] >= w[1]), "the largest first");
        }
    }
}
