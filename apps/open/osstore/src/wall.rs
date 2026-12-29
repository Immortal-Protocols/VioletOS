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
    faceplate::{self as fp, studio as st, Typography},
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
    ("Control center", &["control", "sliders"]),
    ("Icons", &["iconTheme"]),
    ("Violet", &["violet", "button", "side", "talk", "sees", "work"]),
    ("Keyboard and text", &["keyboard", "words", "textmenu", "lens"]),
    ("At the top", &["volume", "battery", "herword", "notifications"]),
    ("Pages", &["pages", "look", "home", "lock", KEY]),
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
mod tests {
    use super::*;
    use crate::app::{Ask, El};
    use crate::front::tests::Stage;
    use crate::wants::Wants;

    /// The pictures of the three, as the store brings them itself (tools/osstore_pictures.py: 720 by 1600, without the two others among the looks, for one of them would stand in its own picture), and all of each for the eye.
    /// OSSTORE_FRONTS=DIR writes DIR/storeall.ppm, storewall.ppm, storeparts.ppm, and DIR/see-*.ppm.
    #[test]
    fn what_the_os_store_shows_of_itself() {
        let Ok(dir) = std::env::var("OSSTORE_FRONTS") else { return };
        let _look = fp::look::hold_worn();
        let dir = std::path::Path::new(&dir);
        for front in ["all", "wall", "parts"] {
            let mut s = Stage::wearing(front, true);
            let end = s.app.page(&s.f, Scr::Main).max();
            for (n, off) in [0.0, 420.0, 900.0, 1700.0, end].into_iter().enumerate() {
                s.app.list().set(off.min(end));
                crate::shot(&s.whole(), dir, &format!("see-{front}-{n}"));
            }
            s.app.list().set(0.0);
            s.app.act(&s.f, Hit::Of(1));
            s.go(2);
            crate::shot(&s.whole(), dir, &format!("see-{front}-looks"));
            s.app.act(&s.f, Hit::Of(0));
            s.app.wear(&s.f, &[ships::form("icons/crayon").unwrap(), ships::form("own.violet/thumb").unwrap()], false, false);
            s.app.pics.insert("icons/crayon.png=".into(), ships::picture("icons/crayon.png=").unwrap());
            s.go(2);
            crate::shot(&s.whole(), dir, &format!("see-{front}-on"));
            let mut s = Stage::wearing(front, true);
            s.app.index.items.retain(|i| i.part != KEY);
            s.go(2);
            crate::shot(&s.whole(), dir, &format!("store{front}"));
        }
    }

    /// For the eye, and for 957 and 958 of the canvas: OSSTORE_FILMS=DIR writes DIR/wall-NNN.ppm and parts-NNN.ppm, sixty a second: thrown to the end and back, a kind out of the bar at the foot, and all of it again.
    #[test]
    fn films_of_the_two_others() {
        let Ok(dir) = std::env::var("OSSTORE_FILMS") else { return };
        let _look = fp::look::hold_worn();
        for (front, throws) in [("wall", 3), ("parts", 6)] {
            let mut s = Stage::wearing(front, false);
            s.film = Some((dir.clone(), front.into(), 0));
            s.go(50);
            for _ in 0..throws {
                s.drag((200.0, 640.0), (196.0, 330.0), 14);
                s.go(36);
            }
            s.go(40);
            for _ in 0..throws / 2 {
                s.drag((200.0, 260.0), (204.0, 690.0), 8);
                s.go(26);
            }
            while s.app.front.moving() || s.app.list_ref().moving() || s.app.list_ref().shown() > 0.0 {
                if !s.app.list_ref().moving() {
                    s.drag((200.0, 260.0), (204.0, 690.0), 8);
                }
                s.go(1);
            }
            s.go(40);
            s.tap(316.0, 756.0);
            s.go(56);
            s.tap(120.0, s.row(1));
            s.go(80);
            s.drag((90.0, 420.0), (300.0, 424.0), 14);
            s.go(80);
        }
    }

    /// The phones on the first page: the name under each, the line under that, where its screen begins, and what a touch does.
    fn cards(s: &Stage) -> Vec<(String, String, [f32; 2], Hit)> {
        let page = s.app.page(&s.f, Scr::Main);
        page.put.into_iter().filter_map(|q| if let El::Phone { first, second, .. } = q.el { Some((first, second, [q.x, q.y], q.hit?)) } else { None }).collect()
    }
    /// What stands over them, small and grey, or as the store comes.
    fn words(s: &Stage) -> Vec<String> {
        s.app.page(&s.f, Scr::Main).put.into_iter().filter_map(|q| if let El::Sub(name) | El::Part(name, _) = q.el { Some(name) } else { None }).collect()
    }
    fn on(s: &mut Stage, repos: &[&str]) {
        let forms: Vec<_> = repos.iter().map(|r| ships::form(r).unwrap()).collect();
        s.app.wear(&s.f, &forms, false, false);
        s.go(2);
    }

    /// (The owner, 28 December: "if you created multiple variations also include them … in the OS Store".) Whichever of the three is on: every look there is stands on the page, once, and its picture names it.
    #[test]
    fn every_look_stands_there_once_however_the_page_is_built() {
        let _look = fp::look::hold_worn();
        let mut all: Vec<String> = ships::items().into_iter().map(|i| i.name).collect();
        all.sort();
        for (front, yours) in [("all", 0), ("wall", 0), ("parts", 1)] {
            let s = Stage::wearing(front, true);
            let mut names: Vec<String> = cards(&s).into_iter().skip(yours).map(|c| c.0.trim_start_matches('\u{2713}').replace('\n', " ")).collect();
            names.sort();
            assert_eq!(names, all, "{front}");
            let page = s.app.page(&s.f, Scr::Main);
            let pics: Vec<&String> = page.put.iter().filter_map(|q| if let El::Phone { pic, .. } = &q.el { Some(pic) } else { None }).collect();
            assert!((1..pics.len()).all(|n| !pics[..n].contains(&pics[n])), "{front}: a card is known by its picture (sift.rs)");
            assert!(pics.iter().all(|p| s.app.pics.contains_key(*p)), "{front}");
        }
    }

    /// 957: twelve from the glass, between the phones and under them; only names, in one line each; a check before what is on the phone.
    #[test]
    fn the_wall_is_three_across_with_only_names() {
        let _look = fp::look::hold_worn();
        let mut s = Stage::wearing("wall", true);
        let all = cards(&s);
        assert_eq!(all[..4].iter().map(|c| c.0.as_str()).collect::<Vec<_>>(), ["Wave", "Ivory", "Flower", "Blossom"], "the newest first");
        assert!(all.iter().all(|c| c.1.is_empty() && !c.0.contains('\n')));
        assert_eq!(words(&s), [""; 0]);
        let e = all[0].2[0] - page::ALL;
        let row = |n: usize| all[3 * n].2[1];
        assert_eq!([all[1].2[0] - all[0].2[0], all[2].2[0] - all[1].2[0]], [page::THREE + 2.0 * e + page::ALL; 2]);
        assert_eq!(360.0 - all[2].2[0] - page::THREE - e, page::ALL, "as far from the glass at both sides");
        assert_eq!(row(0) - e, st::BELOW, "24 under the round keys");
        assert!((1..all.len() / 3).all(|n| (row(n) - row(n - 1) - (row(1) - row(0))).abs() < 0.01), "every row as high as the others");
        // under a phone 12, its name, and the next phone 32 under that
        assert!((row(1) - row(0) - (fp::snap(violet::shop::pics::tall(page::THREE)) + 2.0 * e + page::ALL + 20.0 + page::NEXT)).abs() < 0.51);
        let checked = |s: &Stage| cards(s).into_iter().filter(|c| c.0.starts_with('\u{2713}')).map(|c| c.0[3..].replace('\n', " ")).collect::<Vec<_>>();
        assert_eq!(checked(&s), ["Wall", "Hill"]);
        on(&mut s, &["own.control/slim", "own.violet/thumb", "icons/crayon"]);
        assert_eq!(checked(&s), ["Wall", "Slim", "At your thumb", "Crayon"]);
        // a kind is three across too, and so is what was found, and no word is over either
        s.app.act(&s.f, Hit::Of(3));
        s.go(2);
        assert_eq!((words(&s), cards(&s).len()), (vec![], 3));
        let found = s.app.wall_of(s.app.of_kind(Kind::All));
        assert_eq!((found.way, found.over), (Way::Three, None));
    }

    /// The check stands in the middle together with its name, and nothing of either is over the phone beside it.
    #[test]
    fn the_check_and_its_name_stand_in_the_middle() {
        let _look = fp::look::hold_worn();
        let mut s = Stage::wearing("wall", true);
        on(&mut s, &["own.violet/thumb"]);
        let page = s.app.page(&s.f, Scr::Main);
        for name in ["At your thumb", "Wall"] {
            let q = page.put.iter().find(|q| matches!(&q.el, El::Phone { first, .. } if first == &format!("\u{2713}{name}"))).expect(name);
            let off = (q.y - 200.0).clamp(0.0, page.max());
            s.app.list().set(off);
            let cv = s.whole();
            let (top, mid) = (q.y - off + q.h - 20.0, q.x + q.w / 2.0);
            let ink: Vec<f32> = (0..violet::W as i32).filter(|&x| ((top * 2.0) as i32..((top + 20.0) * 2.0) as i32).any(|y| cv.get(x, y) & 0xFF < 0x90)).map(|x| x as f32 / 2.0).filter(|x| (x - mid).abs() < 60.0).collect();
            let (l, r) = (ink[0], ink[ink.len() - 1] + 0.5);
            assert!(((l + r) / 2.0 - mid).abs() < 1.6, "{name}: {l} to {r} about {mid}");
            assert!(r - l <= page::under(page::THREE) + 8.0, "{name}");
        }
    }

    /// 958: the owner's phone as it is now, beside it what changes all of it; then what is another form of the same beside each other, that the phone came with first.
    #[test]
    fn by_part_begins_with_the_owners_phone() {
        let _look = fp::look::hold_worn();
        let mut s = Stage::wearing("parts", true);
        let all = cards(&s);
        assert_eq!((all[0].0.as_str(), all[0].1.as_str(), all[0].3), ("Your phone", "As it came", Hit::Yours));
        assert_eq!(all[1].0, "Ivory");
        assert_eq!(words(&s), ["Control center", "Icons", "Violet", "Keyboard and text", "At the top", "Pages"]);
        let after = |name: &str| all.iter().skip_while(|c| c.0 != name).skip(1).map(|c| c.0.as_str()).collect::<Vec<_>>();
        assert_eq!(after("Ivory")[..4], ["Hill", "Wave", "Slim", "Firm sliders"], "the sliders after what has a form of its own");
        assert_eq!(after("Thread")[..6], ["At your thumb", "From below", "Her own light", "At the side", "In the middle", "A shade"], "the button beside the way she sits there");
        // every group begins at the left, and its word stands 12 over it
        let page = s.app.page(&s.f, Scr::Main);
        for (n, q) in page.put.iter().enumerate().filter(|(_, q)| matches!(q.el, El::Sub(_))) {
            assert_eq!(page.put[n + 1].x, all[0].2[0]);
            assert!((page.put[n + 1].y - all[0].2[0] + page::ALL - q.y - 20.0 - st::UNDER).abs() < 0.51);
        }
        // it wears what was put on, and says what: first what one sees on it; how the store looks is no news here
        on(&mut s, &["icons/crayon", "own.volume/card"]);
        let own = |s: &Stage| {
            let page = s.app.page(&s.f, Scr::Main);
            page.put.into_iter().find_map(|q| if let El::Phone { pic, second, .. } = q.el { Some((pic, second)) } else { None }).unwrap()
        };
        assert_eq!(own(&s), ("icons/crayon.png=".into(), "Crayon and 1 more".into()));
        assert_eq!(s.app.act(&s.f, Hit::Yours), Some(crate::app::Ask::Open(Scr::Time)), "it leads to Time Machine");
        // what somebody else made of a part nobody knows stands last, and a whole system is what fits first
        let made = |name: &str, part: &str, system: bool, date: i64| Item { repo: format!("ann/{name}"), name: name.into(), part: part.into(), by: "ann".into(), checked: true, system, date, ..Item::default() };
        s.app.index.items.extend([made("Rain", "sounds", false, i64::MAX - 1), made("Night", "", true, i64::MAX)]);
        assert_eq!((words(&s).last().map(String::as_str), cards(&s)[1].0.as_str(), cards(&s).last().unwrap().0.as_str()), (Some("More"), "Night", "Rain"));
    }

    /// Another front begins at its top, whatever was scrolled to before, and none of the old one is left on the glass.
    #[test]
    fn another_front_begins_at_its_top() {
        let _look = fp::look::hold_worn();
        let mut s = Stage::wearing("all", true);
        s.app.list().set(900.0);
        for front in ["wall", "parts", "all"] {
            let form = ships::form(&format!("own.store/{front}")).unwrap_or_else(|| ships::without("own.store/wall").unwrap());
            s.app.wear(&s.f, &[form], front == "all", false);
            s.go(2);
            assert_eq!((fp::look().settings.get(KEY), s.app.list_ref().offset()), (front, 0.0));
            s.app.list().set(700.0);
        }
    }

    /// (28 December, the owner's phone: found with "wall", tried, and the store stood in the search with one phone left.) Tried, put on for good, kept, taken off or gone back from, out of the search, out of a kind and from a page behind another:
    /// what one comes back to is the first page as the store opens with it, to the pixel. And whoever is somewhere else stays there.
    #[test]
    fn another_front_is_seen_as_the_store_opens_with_it() {
        let _look = fp::look::hold_worn();
        let tried = |to: &str| violet::shop::worn::Tried { form: ships::form(to).unwrap(), before: ships::without("own.store/wall").unwrap(), name: "Wall".into(), sign: "system".into() };
        let first = |front: &'static str| {
            let s = Stage::wearing(front, false);
            (s.whole(), s.names())
        };
        let [all, wall] = ["all", "wall"].map(first);
        let both = ships::items().into_iter().flat_map(|i| [ships::TWO, ships::THREE].map(|size| listed(&i, size)));
        let pics: Vec<_> = both.map(|name| (name.clone(), ships::picture(&name).unwrap())).collect();
        // (as Home does it: the store hears that the look is another)
        let turned = |s: &mut Stage, front: &str| {
            fp::look::wear(fp::look::settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio"), ("iconTheme", "rough"), (KEY, front)]));
            s.app.worn(&s.f, 100);
        };
        for from in ["the search", "a kind", "another page"] {
            for does in ["tried", "put on", "kept", "taken off", "gone back from"] {
                let mut s = Stage::wearing(if matches!(does, "tried" | "put on") { "all" } else { "wall" }, false);
                let item = s.app.index.items.iter().position(|i| i.name == "Wall").unwrap() as u16;
                s.app.pics.extend(pics.iter().map(|(name, pic)| (name.clone(), pic.again())));
                s.app.list().set(500.0);
                match from {
                    "the search" => {
                        s.app.act(&s.f, Hit::Kinds);
                        s.app.act(&s.f, Hit::Search);
                        "wall".chars().for_each(|c| s.app.typed_key(&s.f, violet::keyboard::Key::Typed(c)));
                    }
                    "a kind" => drop(s.app.act(&s.f, Hit::Of(1))),
                    _ => s.app.open(&s.f, Scr::Item(0)),
                }
                // (in the middle of it, too)
                s.go(if from == "a kind" { 5 } else { 70 });
                s.app.open(&s.f, Scr::Item(item));
                assert!(!s.app.another_front(), "{from}: nothing is another yet");
                match does {
                    "tried" => {
                        assert_eq!(s.app.act(&s.f, Hit::Try), Some(Ask::Try("own.store/wall".into())));
                        s.app.tried = Some(tried("own.store/wall"));
                        turned(&mut s, "wall");
                    }
                    "put on" => s.app.wear(&s.f, &[ships::form("own.store/wall").unwrap()], false, false),
                    "taken off" => s.app.wear(&s.f, &[ships::without("own.store/wall").unwrap()], true, false),
                    "gone back from" => {
                        s.app.tried = Some(tried("own.store/wall"));
                        s.app.ends(&s.f, false);
                        assert!(!s.app.another_front(), "Home does it");
                        turned(&mut s, "all");
                    }
                    _ => {
                        s.app.tried = Some(tried("own.store/wall"));
                        assert!(s.app.tries_a_front());
                        s.app.ends(&s.f, true);
                    }
                }
                assert_eq!(s.app.another_front(), does != "kept", "{from}, {does}");
                assert!(s.app.shows_the_front(), "{from}, {does}");
                assert_eq!((s.app.stack.len(), s.app.scr()), (1, Scr::Item(item)), "{from}, {does}: it lies on the first page");
                s.app.stack.clear();
                s.app.fit(&s.f);
                // (its sign has drawn itself)
                s.app.since -= std::time::Duration::from_secs(9);
                let (glass, names) = if matches!(does, "taken off" | "gone back from") { &all } else { &wall };
                // (what is only tried is not on the phone yet, and has no check)
                let tried = |n: &String| if does == "tried" { n.trim_start_matches('\u{2713}').to_string() } else { n.clone() };
                assert_eq!(s.names().iter().map(tried).collect::<Vec<_>>(), names.iter().map(tried).collect::<Vec<_>>(), "{from}, {does}");
                assert!(s.whole().px[..] == glass.px[..], "{from}, {does}");
                s.go(3);
                assert!(!s.app.front.moving() && s.whole().px[..] == glass.px[..], "{from}, {does}: and nothing moves");
            }
        }
        // (what is read is not taken away: only the page of one of the three leads there)
        let mut s = Stage::wearing("wall", false);
        s.app.open(&s.f, Scr::Item(0));
        turned(&mut s, "all");
        assert!(s.app.another_front() && !s.app.shows_the_front());
        assert_eq!(s.app.scr(), Scr::Item(0));
    }

    /// The store beside its loop: which pictures it asks for and lets go of (wants.rs), each of them there at once.
    struct Has {
        wants: Wants,
        /// The large ones that were asked for since this was looked at, and how many of any kind were let go of.
        large: Vec<String>,
        gone: usize,
    }
    impl Has {
        fn go(&mut self, s: &mut Stage, frames: usize) {
            for _ in 0..frames {
                if let Some([near, soon]) = self.wants.now(&s.app, &s.f, 0, violet::frame::time()) {
                    let all: Vec<String> = near.iter().chain(&soon).cloned().collect();
                    self.gone += violet::shop::pics::trim(&mut s.app.pics, &all).len();
                    for p in all.into_iter().filter(|p| p != "home" && !s.app.pics.contains_key(p)).collect::<Vec<_>>() {
                        s.app.pics.insert(p.clone(), ships::picture(&p).unwrap());
                        self.large.extend(Some(p).filter(|p| p.ends_with(ships::LARGE)));
                    }
                }
                s.go(1);
            }
        }
        fn since(&mut self) -> (usize, usize) {
            (std::mem::take(&mut self.large).len(), std::mem::take(&mut self.gone))
        }
    }
    /// (The owner's phone, 28 December: with a letter 12 of 37 pictures of the movement took longer than 20 ms, up to 47, where three are beside each other, and 2 or 3 where two are.) While the phones go to their places nothing is asked for that
    /// nobody sees, and nothing is let go of; however fast letters come. A moment after that the large picture of all that is in sight is there, and that of one a finger comes down on at once.
    #[test]
    fn nothing_is_read_or_let_go_of_for_a_letter() {
        let _look = fp::look::hold_worn();
        for front in ["all", "wall", "parts"] {
            let mut s = Stage::wearing(front, false);
            let mut has = Has { wants: Wants::default(), large: Vec::new(), gone: 0 };
            has.go(&mut s, 60);
            assert!(has.since().0 >= 4, "{front}: those in sight as the store is opened");
            s.app.act(&s.f, Hit::Kinds);
            has.go(&mut s, 60);
            s.app.act(&s.f, Hit::Search);
            has.go(&mut s, 90);
            has.since();
            for (key, wait) in [('w', 38), ('a', 12), ('l', 12), ('l', 38), ('<', 9), ('<', 9), ('<', 20), ('<', 38), ('e', 38)] {
                s.app.typed_key(&s.f, if key == '<' { violet::keyboard::Key::Back } else { violet::keyboard::Key::Typed(key) });
                has.go(&mut s, wait);
                assert_eq!(has.since(), (0, 0), "{front}: {key}");
            }
            has.go(&mut s, 60);
            let large = |s: &Stage, name: &str| s.app.index.items.iter().find(|i| i.name == name).map(|i| ships::large(&i.picture)).unwrap();
            let first = s.names()[0].trim_start_matches('\u{2713}').to_string();
            assert!(s.app.pics.contains_key(&large(&s, &first)), "{front}: {first}");
            // (it stands there as the finger lifts)
            s.app.act(&s.f, Hit::Clear);
            has.go(&mut s, 40);
            has.since();
            let page = s.app.page(&s.f, Scr::Main);
            let q = page.put.iter().find(|q| matches!(&q.el, El::Phone { .. }) && q.y > 130.0 && matches!(q.hit, Some(Hit::Item(_)))).unwrap();
            let Some(Hit::Item(n)) = q.hit else { unreachable!() };
            let its = ships::large(&s.app.item(n).unwrap().picture);
            s.app.pics.remove(&its);
            let off = s.app.list_ref().shown();
            s.touch(violet::device::TOUCH_DOWN, q.x + 40.0, q.y - off + 40.0);
            has.go(&mut s, 2);
            assert!(s.app.pics.contains_key(&its), "{front}: {its}");
            s.touch(violet::device::TOUCH_UP, q.x + 40.0, q.y - off + 40.0);
        }
    }

    /// How many of the phones a finger throws by are empty, with pictures read one after the other in `reads` ms each (net.rs), let go of as the store does (`near`, `trim`): of the page thrown from end to end and back in 1.2 s each way,
    /// `after` so many seconds. (How many pictures of the glass show an empty phone, the most of them at once.)
    fn late(front: &'static str, reads: f32, after: f32) -> (usize, usize) {
        let mut s = Stage::wearing(front, true);
        let (ends, home) = (s.app.page(&s.f, Scr::Main).max(), s.app.pics.remove("home"));
        s.app.pics.clear();
        s.app.pics.extend(home.map(|h| ("home".to_string(), h)));
        // (what the page shows is read first, then the large ones; and what may come next while nothing moves: net.rs)
        let (mut waits, mut asked, mut has) = ([(); 3].map(|_| std::collections::VecDeque::<String>::new()), std::collections::HashSet::new(), 0.0);
        let mut wants = Wants::default();
        let (mut late, mut most) = (0, 0);
        let stands = (after * 60.0) as usize;
        for n in 0..stands + 144 {
            let t = n.saturating_sub(stands) as f32 / 72.0;
            s.app.list().set(ends * if t < 1.0 { t } else { 2.0 - t });
            let now = violet::frame::time() + std::time::Duration::from_micros(16_667 * n as u64);
            if let Some([near, soon]) = wants.now(&s.app, &s.f, 0, now) {
                for gone in violet::shop::pics::trim(&mut s.app.pics, &near.iter().chain(&soon).cloned().collect::<Vec<_>>()) {
                    asked.remove(&gone);
                }
                waits[1].retain(|p| near.contains(p) || !asked.remove(p));
                for (p, later) in near.into_iter().map(|p| (p, false)).chain(soon.into_iter().map(|p| (p, true))).filter(|p| p.0 != "home") {
                    if asked.insert(p.clone()) {
                        waits[if later { 2 } else { usize::from(p.ends_with(ships::LARGE)) }].push_back(p);
                    } else if let Some(at) = waits[2].iter().position(|q| *q == p).filter(|_| !later) {
                        waits[2].remove(at);
                        waits[0].push_back(p);
                    }
                }
            }
            has += 16.7;
            while has >= reads {
                has -= reads;
                let Some(p) = waits.iter_mut().take(if n < stands { 3 } else { 2 }).find_map(|w| w.pop_front()) else { break };
                s.app.pics.insert(p.clone(), ships::picture(&p).unwrap());
            }
            let off = s.app.list_ref().offset();
            let empty = s.app.page(&s.f, Scr::Main).put.iter().filter(|q| matches!(&q.el, El::Phone { pic, .. } if !s.app.pics.contains_key(pic)) && q.y - off < 724.0 && q.y + q.h - 40.0 - off > 0.0).count();
            if n >= stands && empty > 0 {
                (late, most) = (late + 1, most.max(empty));
            }
        }
        (late, most)
    }
    /// All of the first page is there three seconds after the store was opened, and stays, however it is thrown: none of its pictures is late any more. (Worked out, not measured on the phone: each picture is taken to need 84 ms there, as long as five of a movement, net.rs.)
    #[test]
    fn no_picture_of_the_first_page_is_late() {
        let _look = fp::look::hold_worn();
        for front in ["all", "wall", "parts"] {
            let after = late(front, 84.0, 3.0);
            println!("{front}: of 144 pictures {:?} with an empty phone at once, {after:?} after 3 s", late(front, 84.0, 0.0));
            assert_eq!(after, (0, 0), "{front}");
        }
    }

    /// How long a picture of each takes while a finger throws it from end to end: OSSTORE_CLOCK=1 cargo test --release -p osstore how_long_the_three_take -- --nocapture.
    #[test]
    fn how_long_the_three_take() {
        if std::env::var_os("OSSTORE_CLOCK").is_none() {
            return;
        }
        let _look = fp::look::hold_worn();
        for front in ["all", "wall", "parts"] {
            let mut s = Stage::wearing(front, true);
            let end = s.app.page(&s.f, Scr::Main).max();
            // (the quickest of five for each place on the page: what else the computer does is not the store's)
            let mut best = vec![f64::MAX; 240];
            for _ in 0..5 {
                for (n, best) in best.iter_mut().enumerate() {
                    s.app.list().set(end * n as f32 / 239.0);
                    let t = std::time::Instant::now();
                    s.app.draw(&mut s.cv, &s.f, &s.fonts);
                    *best = best.min(t.elapsed().as_secs_f64() * 1000.0);
                }
            }
            best.sort_by(f64::total_cmp);
            println!("{front}: {:.2} ms a picture, {:.2} at 95 of a hundred, {:.2} the longest", best[120], best[228], best[239]);
        }
    }
}
