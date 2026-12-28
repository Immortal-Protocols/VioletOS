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
mod tests {
    use super::*;
    use crate::{
        faceplate::look,
        shop::{arrival::Goal, page::Pen, parts::Says},
        Canvas,
    };
    use std::collections::HashMap;

    type P = Page<Act, ()>;

    fn key(word: &str) -> Option<(Arrival, bool)> {
        Some((Arrival::new(&Goal::Key(Says::word(word))), true))
    }
    fn figure(n: &str, word: &str, act: Option<Act>) -> (String, String, Option<Act>) {
        (n.into(), word.into(), act)
    }
    fn sunslip() -> Product {
        Product {
            name: "Sunslip".into(),
            line: "Steer through red canyons".into(),
            sign: p::of_app("sunslip", "Sunslip"),
            figures: vec![figure("12", "stars", None), figure("1,204", "downloads", Some(Act::Versions(From::Downloads))), figure("3", "versions", Some(Act::Versions(From::Count)))],
            key: key("Open"),
            rest: true,
            text: "Fly low and fast over the red sand. One finger steers, and what you brush past makes you faster.".into(),
            maker: Some(("@Leanderlorenzo".into(), "14 apps in the store".into())),
            forks: vec![Fork { name: "Sunslip".into(), by: "By @Leanderlorenzo".into(), ..Fork::default() }, Fork { name: "Night flight".into(), by: "@kaito-n".into(), count: "12".into(), leads: true }],
            modded: true,
            facts: vec![Fact::new("Category", "Games"), Fact::new("Version", "1.2").leads(Act::Versions(From::Row)), Fact::new("Size", "410 KB")],
            ..Product::default()
        }
    }
    /// One that knows much, one that only is on this phone, and one of which nothing is known but that it is there.
    fn some() -> Vec<(&'static str, Product)> {
        let own = Product { name: "Rounds".into(), line: "Only on this phone".into(), sign: "myviolet".into(), key: key("Open"), rest: true, modded: true, facts: vec![Fact::new("Size", "300 KB"), Fact::new("Saved data", "1.2 MB")], ..Product::default() };
        let bare = Product { name: "Chess".into(), sign: "chess".into(), key: key("Open"), facts: vec![Fact::new("Version", "Part of Violet")], ..Product::default() };
        vec![("sunslip", sunslip()), ("own", own), ("bare", bare)]
    }
    fn lay(it: Product) -> P {
        page(&Typography::load(), it, &|act| act)
    }
    fn draw(page: &P, off: f32, dark: bool) -> Canvas {
        let (f, none) = (Typography::load(), HashMap::new());
        let pen = Pen { f: &f, pics: &none, t: 9.0, still: true, lit: 0.0, tone: &|_| 0.0, pressed: &|_| Default::default(), star: None, ask: "", face: &|_, _, _, _| {}, own: &|_, _: &(), _, _, _| {}, moves: &|_| false };
        let mut cv = Canvas::new(crate::W, crate::H);
        cv.in_the_dark(dark);
        pen.page(&mut cv, page, off, Act::Back, (&[], 0.0));
        cv
    }
    fn held() -> impl Drop {
        let held = look::hold_worn();
        look::wear(look::settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio")]));
        held
    }

    /// Whatever is known of it, everything has a place of its own, and at its beginning, as one comes to it, one black key is to be seen and no other: the one that opens it.
    #[test]
    fn one_thing_stands_under_the_other_and_one_black_key_is_in_sight() {
        let _held = held();
        for (name, it) in some() {
            let page = lay(it);
            let mut under = p::BELOW - 12.0;
            for q in page.put.iter().skip(2).filter(|q| !matches!(q.el, El::Star(_) | El::Figure(..) | El::Centre(..))) {
                assert!(q.y >= under && q.y.fract() == 0.0 && q.x >= p::TX && q.x + q.w <= p::TX + p::TW, "{name}: at {} from {under}", q.y);
                under = q.y + q.h;
            }
            assert_eq!(page.height, under + ENDS);
            let black: Vec<f32> = page.put.iter().filter(|q| matches!(q.el, El::Arrival(..) | El::Key { .. })).map(|q| q.y).collect();
            assert!(black[0] + st::KEY_H <= 700.0 && black[1..].iter().all(|y| *y >= 800.0), "{name}: {black:?}");
        }
    }

    /// The figures stand where they stand on every page of the stores, and each leads where it says; the round key and the row of the version as well.
    #[test]
    fn what_can_be_touched_leads_where_it_says() {
        let _held = held();
        let page = lay(sunslip());
        let at = |x: f32, y: f32| page.hit(x, y, 0.0, Act::Back).map(|h| h.0);
        assert_eq!([at(65.0, 560.0), at(180.0, 560.0), at(295.0, 560.0)], [None, Some(Act::Versions(From::Downloads)), Some(Act::Versions(From::Count))]);
        assert_eq!((at(34.0, 66.0), at(326.0, 66.0), at(180.0, 640.0), at(180.0, 300.0)), (Some(Act::Back), Some(Act::Rest), Some(Act::Key), None));
        let version = page.put.iter().find(|q| matches!(&q.el, El::Line { name, .. } if name == "Version")).unwrap();
        assert_eq!(page.hit(100.0, 400.0, version.y - 380.0, Act::Back).map(|h| h.0), Some(Act::Versions(From::Row)));
        assert_eq!(lay(Product { rest: false, ..sunslip() }).hit(326.0, 66.0, 0.0, Act::Back), None);
        // (without her key it ends sooner, and nothing else stands anywhere else)
        let plain = lay(Product { modded: false, ..sunslip() });
        assert_eq!(page.height - plain.height, st::KEY_H + p::GAP);
    }

    /// PRODUCT_SHOTS=DIR writes what these pages look like.
    #[test]
    fn preview() {
        let Ok(dir) = std::env::var("PRODUCT_SHOTS") else { return };
        let _held = held();
        let save = |name: &str, cv: &Canvas| {
            let mut out = format!("P6 {} {} 255\n", cv.w, cv.h).into_bytes();
            out.extend(cv.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
            std::fs::write(format!("{dir}/product-{name}.ppm"), out).unwrap();
        };
        for dark in [false, true] {
            let tail = if dark { "-dark" } else { "" };
            for (name, it) in some() {
                let page = lay(it);
                save(&format!("{name}{tail}"), &draw(&page, 0.0, dark));
                save(&format!("{name}-foot{tail}"), &draw(&page, page.max(), dark));
            }
        }
    }
}
