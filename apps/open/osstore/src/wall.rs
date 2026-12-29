//! How the looks stand on the first page: which, in which order, what stands over them and how many are beside each other. That is all this says, and all that is another where the page is built another way; the rest is front.rs.
//!
//! It stands three ways, and which of them is a look of the phone as every other (`fp.osfront`, to be had in the store itself: ships.rs). The owner, 28 December: "I need more variations", and of those drawn: "if you created multiple
//! variations also include them … in the OS Store". All of them have the same foot, the same search and the same page behind a phone:
//! - **all**, as the store comes (956 of the canvas): the newest first, two across.
//! - **wall** (957): three across, and under a phone its name alone, with a check before it where it is on the phone. Who made it is said on its page: there is no room for that here, and half of a name says nobody.
//! - **parts** (958): the owner's own phone as it is now, beside it what would change all of it; then two across by what they change, under small grey words, so what is another form of the same stands together, and the one the phone came with
//!   stands first.
//!
//! The pictures are as small as a list shows them (`Picture::listed`), so the store has all of them at once, and none is late however a finger throws the page. (They were whole ones, of which there is room for eighteen: of the twenty-five
//! looks a throw from one end to the other left six phones empty at a time, 28 December.)
use crate::app::{App, Hit, Page, Scr};
use crate::data::Item;
use crate::front::Kind;
use crate::ships;
use violet::{
    faceplate::{self as fp, Typography},
    shop::page::{self, Card},
};

/// Some of them, with the small word over them.
pub struct Part<'a> {
    pub over: Option<&'static str>,
    pub items: Vec<&'a Item>,
    /// How they stand.
    pub way: Way,
}
/// Two beside each other with the maker under the name, the owner's own phone before them or not; or three with only their names.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Way {
    Two,
    Yours,
    Three,
}

/// Which of the three the store wears.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Front {
    All,
    Wall,
    Parts,
}
/// The setting that says it.
pub const KEY: &str = "osfront";
impl Front {
    pub fn worn() -> Front {
        match fp::look().settings.get(KEY) {
            "wall" => Front::Wall,
            "parts" => Front::Parts,
            _ => Front::All,
        }
    }
}

/// What of the phone stands together, under which word: the parts of what comes with it (violet::shop::worn) and those a change of somebody else's may name (tools/os_store.py `PARTS`). What is in none of them stands last.
const TOGETHER: [(&str, &[&str]); 6] = [
    ("Control center", &["control", "sliders", "behind"]),
    ("Icons", &["iconTheme"]),
    ("Violet", &["violet", "button", "side", "talk", "work"]),
    ("Keyboard and text", &["keyboard", "words", "textmenu", "lens"]),
    ("At the top", &["volume", "battery", "herword", "notifications"]),
    ("Pages", &["pages", "look", "home", "lock", KEY, violet::shop::bar::KEY]),
];
const REST: &str = "More";
/// These change all of the phone one sees.
const WHOLE: [&str; 2] = ["pages", "look"];

impl App {
    /// All of that kind. No word says which it is, neither here nor over the newest: the key at the foot does. (The owner, 28 December: "I don't like the top new category label text there".)
    pub fn wall(&self, kind: Kind) -> Vec<Part<'_>> {
        let (items, chosen) = (self.of_kind(kind), kind != Kind::All);
        match Front::worn() {
            Front::Wall => vec![Part { over: None, items, way: Way::Three }],
            Front::Parts if !chosen => self.by_part(items),
            _ => vec![Part { over: None, items, way: Way::Two }],
        }
    }
    /// What was found, `items`: the same without a word over it.
    pub fn wall_of<'a>(&self, items: Vec<&'a Item>) -> Part<'a> {
        Part { over: None, items, way: if Front::worn() == Front::Wall { Way::Three } else { Way::Two } }
    }
    fn by_part<'a>(&self, items: Vec<&'a Item>) -> Vec<Part<'a>> {
        if items.is_empty() {
            return Vec::new();
        }
        let fits = items.iter().position(|i| i.system || WHOLE.contains(&i.part.as_str())).unwrap_or(0);
        let mut left = items;
        let mut all = vec![Part { over: None, items: vec![left.remove(fits)], way: Way::Yours }];
        for (over, parts) in TOGETHER {
            let (mut these, others): (Vec<_>, Vec<_>) = left.into_iter().partition(|i| !i.system && parts.contains(&i.part.as_str()));
            left = others;
            // (what the phone came with is what the others are another form of)
            these.sort_by_key(|i| (parts.iter().position(|p| *p == i.part), !ships::came(&i.repo)));
            all.push(Part { over: Some(over), items: these, way: Way::Two });
        }
        all.push(Part { over: Some(REST), items: left, way: Way::Two });
        all.retain(|part| !part.items.is_empty());
        all
    }

    /// Onto the page. `gap`: over the first of them.
    pub(super) fn hangs(&self, page: &mut Page, f: &Typography, parts: &[Part], gap: f32) {
        for (n, part) in parts.iter().enumerate() {
            match part.over {
                // (small and grey, as over a group of Settings)
                Some(name) => page.group(name),
                None if n == 0 => page.height += gap,
                None => {}
            }
            match part.way {
                Way::Three => page.thirds(part.items.iter().map(|i| self.third(f, i)).collect()),
                Way::Two => page.phones(part.items.iter().map(|i| self.card(f, i)).collect(), false),
                Way::Yours => page.phones([self.own_phone(f)].into_iter().chain(part.items.iter().map(|i| self.card(f, i))).collect(), false),
            }
        }
    }
    /// One of three: its name, all of it.
    fn third(&self, f: &Typography, item: &Item) -> Card<Hit> {
        let first = if self.on(item) { page::checked(f, &item.name) } else { page::whole(f, &item.name, page::THREE) };
        Card { pic: listed(item, ships::THREE), sign: String::new(), first, second: String::new(), hit: Some(Hit::Item(self.number(item))) }
    }
    /// The owner's own phone: how Home looks now, and what is on it that it did not come with. It leads to Time Machine, where that is the first.
    fn own_phone(&self, f: &Typography) -> Card<Hit> {
        let home = self.home_now();
        // (what one sees on it is named, and is the last of them; how its store looks is seen here already)
        let mut own = self.installed.own().filter(|c| c.part != KEY).collect::<Vec<_>>();
        own.sort_by_key(|c| self.index.find(&c.at.repo).is_some_and(|i| i.picture == home));
        let mut own = own.into_iter().map(|c| c.name.as_str()).collect::<Vec<_>>();
        let second = match (own.pop(), own.len()) {
            (None, _) => "As it came".to_string(),
            (Some(name), 0) => name.into(),
            (Some(name), n) => format!("{name} and {n} more"),
        };
        Card { pic: format!("{home}{}", ships::YOURS), sign: String::new(), first: "Your phone".into(), second: violet::shop::parts::short(f, &second, page::under(page::TWO)), hit: Some(Hit::Yours) }
    }
    /// Whether another first page is tried.
    pub fn tries_a_front(&self) -> bool {
        self.tried.as_ref().is_some_and(|t| t.form.key == KEY)
    }
    /// Whether the first page stands another way than when this was asked last.
    pub fn another_front(&mut self) -> bool {
        std::mem::take(&mut self.front.other)
    }
    /// What is in front is the page of one of the three, and one sees it on the first page only: from now on it lies on that, whatever led to it (a search, a kind), and that begins at its top. False: something else is in front.
    pub fn shows_the_front(&mut self) -> bool {
        let one = matches!(self.scr(), Scr::Item(i) if self.item(i).is_some_and(|i| i.part == KEY));
        if one {
            self.front.begins();
            let between = self.stack.len().saturating_sub(1);
            self.stack.drain(..between);
        }
        one
    }
}
/// The picture of one on the first page as it stands now.
pub fn picture(item: &Item) -> String {
    listed(item, if Front::worn() == Front::Wall { ships::THREE } else { ships::TWO })
}
/// The name of a look's picture as large as a list shows it, `size` (ships.rs): so all of them have room at once.
pub fn listed(item: &Item, size: &str) -> String {
    if item.picture.is_empty() { String::new() } else { format!("{}{size}", item.picture) }
}

#[cfg(test)]
mod tests;
