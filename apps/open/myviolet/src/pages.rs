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
        Some(page::room(at))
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
mod tests;
