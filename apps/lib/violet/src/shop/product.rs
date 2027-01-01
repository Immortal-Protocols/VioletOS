//! The page of an app, wherever it is opened: in the App Store, whoever made it, and in My Violet. (The owner, 27 December, late, of the one My Violet had: "I want that one to look like the
//! App Store's detail page of an app, not like yours with this grey box around the icon, super ugly".) At its head its name and one line; in the middle its phone, with the picture of it, or
//! where there is none its sign on the page's grey; its figures; and the one black key, which says what there is to do: Install, how much of it is there, Open, Update. All of that is one
//! glass full. Then the maker's words, who made it, its forks with Violet's key under them, and in rows what else is known of it: one of those leads to its versions (versions.rs). What is
//! done with it more rarely is behind the round key in the corner.
//!
//! An application says what there is (`Product`) and what a touch on it does there (`hit`): what nobody knows is left out, and leaves no gap. What comes of it is a page of the stores
//! (page.rs), drawn and touched by their pen.
use super::{
    arrival::{Arrival, Focus},
    page::{El, Page, Trail, ONE},
    parts as p, pics,
};
use crate::faceplate::{studio as st, Typography};

/// What a touch on these pages is. What it does there is each application's own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Back,
    /// The picture on its phone.
    Look,
    /// The black key.
    Key,
    Star,
    /// The round key in the corner: the rest of what one does with it.
    Rest,
    /// To its versions, from here or there on the page: each place answers a finger by itself.
    Versions(From),
    /// Down to its forks; and one of those, by its place.
    Forks,
    Fork(u8),
    Maker,
    Mod,
    /// Into the App Store with it: its code for everybody, and a finished build.
    Share,
    /// On the page of its versions: a row, by its place, which opens or closes; and the key in it.
    Row(u8),
    Take(u8),
    /// Change the selected release or future update preference.
    ReleaseChoice,
}

/// What leads to the versions: how often it was fetched, how many there are, and the row that says which one it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum From {
    Downloads,
    Count,
    Row,
}

/// What there is to say of it.
#[derive(Clone, Default)]
pub struct Product {
    pub name: String,
    pub line: String,
    /// What its picture goes by among those the page is drawn with, and the sign where there is none ("": the picture is on its way). `looks`: a touch on it does something.
    pub pic: String,
    pub sign: String,
    pub looks: bool,
    /// Up to three, each over its word, and what a touch on it is.
    pub figures: Vec<(String, String, Option<Act>)>,
    /// The black key as it stands now, and whether it can be pressed.
    pub key: Option<(Arrival, bool)>,
    /// The star beside that key: given, or not. None: there is none to give.
    pub star: Option<bool>,
    pub rest: bool,
    pub text: String,
    /// Who made it, and a line about them.
    pub maker: Option<(String, String)>,
    /// What came of it, and before that it itself.
    pub forks: Vec<Fork>,
    /// Violet can change it: her key.
    pub modded: bool,
    pub facts: Vec<Fact>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fork {
    pub name: String,
    pub by: String,
    pub count: String,
    /// A touch on it leads somewhere.
    pub leads: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Fact {
    pub name: &'static str,
    pub value: String,
    pub act: Option<Act>,
}
impl Fact {
    pub fn new(name: &'static str, value: impl Into<String>) -> Fact {
        Fact { name, value: value.into(), act: None }
    }
    pub fn leads(self, act: Act) -> Fact {
        Fact { act: Some(act), ..self }
    }
}

/// The line under a page's name is no wider than this: the round keys are beside it.
pub const LINE_W: f32 = 220.0;
/// Where its phone's screen begins; under its body the figures, under those the key.
const PHONE_Y: f32 = 110.0;
const UNDER: f32 = 20.0;
/// Under its last row.
const ENDS: f32 = 48.0;

/// The page.
pub fn page<H: Copy, O>(f: &Typography, it: Product, hit: &dyn Fn(Act) -> H) -> Page<H, O> {
    let mut page = Page::new(800.0, true);
    page.right = it.rest.then(|| ("more", hit(Act::Rest)));
    page.head(&it.name, &p::short(f, &it.line, LINE_W));
    let high = pics::tall(ONE);
    page.at(180.0 - ONE / 2.0, PHONE_Y, ONE, high, El::Phone { pic: it.pic, sign: it.sign, first: String::new(), second: String::new(), focus: Focus::default() }, it.looks.then(|| hit(Act::Look)));
    page.height = PHONE_Y + high + 4.0;
    if !it.figures.is_empty() {
        page.figures(UNDER, it.figures.into_iter().map(|(figure, word, act)| (figure, word, act.map(hit))).collect());
    }
    if let Some((key, on)) = it.key {
        let from = page.put.len();
        page.arrival(UNDER, key, hit(Act::Key), on);
        if let Some(given) = it.star {
            page.star(from, given, hit(Act::Star));
        }
    }
    if !it.text.is_empty() {
        page.text(f, UNDER, &it.text);
    }
    if let Some((name, line)) = it.maker {
        page.group("Made by");
        page.row(0.0, El::Row { sign: String::new(), face: true, first: name, second: line, trail: Trail::Arrow }, Some(hit(Act::Maker)));
    }
    // (under the forks, where the owner wants her key; without any at the end, for no other black key is to be seen where this one is)
    let forks = !it.forks.is_empty();
    if forks {
        page.group("Forks");
        page.tree(it.forks.into_iter().enumerate().map(|(n, k)| (k.leads.then(|| hit(Act::Fork(n as u8))), k.name, k.by, k.count, n.min(1))).collect());
        if it.modded {
            page.violet(p::GAP, MOD, hit(Act::Mod));
        }
    }
    if !it.facts.is_empty() {
        page.group("Information");
        for (n, fact) in it.facts.iter().enumerate() {
            page.line(if n > 0 { p::GAP } else { 0.0 }, fact.name, &fact.value, fact.act.is_some(), fact.act.map(hit));
        }
    }
    if it.modded && !forks {
        page.violet(st::APART, MOD, hit(Act::Mod));
    }
    page.height += ENDS;
    page
}
const MOD: &str = "Mod with Violet";

#[cfg(test)]
mod tests;
