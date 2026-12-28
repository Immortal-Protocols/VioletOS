//! What comes with the phone and stands in the store as every other change does, beside what people made: four icon sets, the control center
//! as a hill and as a slim one, Violet at one's thumb, the menu over a word like smoke, the volume in a card, and a rounder keyboard. Each has a page, a picture of a phone with it, and a place in Time Machine. Only nothing has to be built for one: all of it is on the phone already, and one setting says which
//! form of a part is worn (violet::shop::worn). So Install puts it on at once, for the whole phone, and no Mac and no restart is needed. Of
//! each part one form is on at a time. The store never asks GitHub about them, and nobody counts their stars.
//!
//! (The owner, 25 December, of the icon sets: "so I can test the OS store with some things". 26 December: "a few ideas so the OS Store is not
//! as empty: bring in the control center variation, as main the one we have now, and then the one that is having space left and right", "as a
//! thing to download: the 503 variant of the agent". 27 December: "in the OS Store I don't want the card, I want the other variant available, with
//! more edge space, that we liked, like 391"; "the at your thumb is not really working, because I don't see the agent there"; and in the evening, of the menu over a word: "black, as it is, refined, default, and put
//! 630 Smoke, one with the words, in the OS Store".)
use crate::data::{Item, Kept, Ref};
use crate::time::Part as Change;
use violet::{
    faceplate::{self, look, sets},
    shop::{
        pics::{self, Picture},
        worn::{self, Form, Tried, Word},
    },
    top::Say,
};

/// A part of the phone that comes in more than one form.
struct Part {
    /// How the address of each begins, in the store's list, in what is installed and in Time Machine's. No repository on GitHub is called so: the
    /// name of an owner there has no dot in it. (The icon sets were here before that was thought of, and a phone's Time Machine knows them.)
    at: &'static str,
    /// The setting (worn.rs `PARTS`).
    key: &'static str,
    /// Its place among the store's categories.
    category: usize,
    /// What a phone shows there as it came: a picture of the store's.
    came: &'static str,
    /// What the top edge says when that is back, and its sign, where it has no name in the store.
    back: (&'static str, &'static str),
    /// What Violet is asked for by whoever wants one of their own.
    asks: &'static str,
    /// There is black on their pictures beside the line between yours and theirs.
    dark: bool,
    /// The application one sees it in, where that is not Home: tried, it is there one is led to.
    seen_in: &'static str,
}
const PARTS: [Part; 7] = [
    Part { at: "icons/", key: "iconTheme", category: 0, came: "home", back: ("Your old icons are back", "home"), asks: "Make my own icon set out of NAME and change this: ", dark: false, seen_in: "" },
    Part { at: "own.control/", key: "control", category: 0, came: "own.control/hill.png", back: ("Your control center is back", "pill"), asks: "Make my own control center out of NAME and change this: ", dark: true, seen_in: "" },
    Part { at: "own.violet/", key: "violet", category: 2, came: "own.violet/side.png", back: ("Violet comes as before", "thumb"), asks: "Change where you sit on Home and how you open. Start from NAME and change this: ", dark: true, seen_in: "" },
    Part { at: "own.side/", key: "side", category: 2, came: "own.side/called.png", back: ("Nothing stays at the side", "edge"), asks: "Change how you stand at the side of the glass while you listen. Start from NAME and change this: ", dark: true, seen_in: "" },
    Part { at: "own.text/", key: "textmenu", category: 0, came: "own.text/black.png", back: ("Your text menu is back", "words"), asks: "Make my own text menu out of NAME and change this: ", dark: true, seen_in: "faceplate-notes" },
    Part { at: "own.volume/", key: "volume", category: 0, came: "own.volume/side.png", back: ("Volume is at the side again", "volume"), asks: "Make my own volume bar out of NAME and change this: ", dark: true, seen_in: "" },
    Part { at: "own.keys/", key: "keyboard", category: 0, came: "own.keys/own.png", back: ("Your keyboard is back", "keyboard"), asks: "Make my own keyboard out of NAME and change this: ", dark: false, seen_in: "faceplate-notes" },
];
/// Those the look of this phone has a setting for.
fn parts() -> impl Iterator<Item = &'static Part> {
    PARTS.iter().filter(|p| worn::parts().any(|w| w.0 == p.key))
}
const ICONS: usize = 0;

/// The line in the middle of the phone, its drop too.
const MIDDLE: [f32; 2] = [0.5; 2];

struct One {
    part: usize,
    /// What the setting says.
    id: &'static str,
    name: &'static str,
    line: &'static str,
    text: &'static str,
    /// Its sign wherever it is named; "": a house in its own hand, whatever is on the phone (an icon set).
    sign: &'static str,
    /// The day it was made.
    made: i64,
    /// Where the line between the phone as it is and with this one stands at first, of its width, and its drop, of its height: where they hide nothing of what matters. 0: at the left
    /// end, and all of the new one is seen.
    cut: [f32; 2],
}
/// 25 December 2026; the morning of the 27th, when each of the others was made, or made anew (the first of these stands first in the store); and that evening.
const SETS: i64 = 1_798_188_960;
const NEW: i64 = 1_798_362_000;
const LATE: i64 = 1_798_405_200;
/// The next morning. (The owner, 28 December, of the volume in its card at the top: "can add to the OS store".)
const CARD: i64 = 1_798_448_400;
/// And of the keyboard. ("Put 897 Keyboard: rounder, closer in the store.")
const KEYS: i64 = 1_798_452_000;
const ALL: [One; 12] = [
    One { part: 6, id: "round", name: "Round keys", line: "A rounder keyboard", text: "The keys of the keyboard are rounder, a little larger and closer to each other. Touch the text of a note to see them.", sign: "keyboard", made: KEYS, cut: MIDDLE },
    One { part: 5, id: "card", name: "Volume card", line: "Volume at the top", text: "The volume shows itself in a card at the top of the glass, and not at the side by its keys. Press a volume key to see it.", sign: "volume", made: CARD, cut: [0.0, 0.5] },
    One { part: 4, id: "smoke", name: "Smoke", line: "The text menu, see-through", text: "The menu over a word is like dark glass: what lies under it shows through. Touch a word twice to see it.", sign: "words", made: LATE, cut: MIDDLE },
    One { part: 1, id: "hill", name: "Hill", line: "Control center, side to side", text: "The control center as Violet comes with it: from side to side, and its lower edge one soft hill.", sign: "pill", made: NEW + 4, cut: MIDDLE },
    One { part: 1, id: "slim", name: "Slim", line: "A narrow control center", text: "The control center with room at both sides. Pull on it, and it becomes all of the screen, and Violet.", sign: "pill", made: NEW + 3, cut: MIDDLE },
    One { part: 2, id: "thumb", name: "At your thumb", line: "Violet at the foot of Home", text: "Violet sits at the foot of Home, right at your thumb. Touch her and slide to Talk, Build, Mod or Other. In an app you hold the side key.", sign: "thumb", made: NEW + 2, cut: [0.0, 0.5] },
    One { part: 2, id: "below", name: "From below", line: "Pull Violet up on Home", text: "On Home, swipe up from the lower edge. Violet comes up with your finger and lets go of the glass, and you slide on to Talk, Build, Mod or Other. In an app you hold the side key.", sign: "gesture", made: NEW + 1, cut: [0.0, 0.5] },
    One { part: 3, id: "stays", name: "At the side", line: "Violet stays at the side", text: "While Violet listens her black stays at the side, by the side key, wherever you called her. Pull on it and her page opens, push it back and she goes.", sign: "edge", made: NEW, cut: MIDDLE },
    One { part: ICONS, id: "loop", name: "Loop", line: "Icons in one thin line", text: "Every icon on your phone, each drawn in one go with a small loop where the line turns.", sign: "", made: SETS + 3, cut: MIDDLE },
    One { part: ICONS, id: "crayon", name: "Crayon", line: "Icons in thick crayon", text: "Every icon on your phone, drawn with a thick crayon.", sign: "", made: SETS + 2, cut: MIDDLE },
    One { part: ICONS, id: "pebble", name: "Pebble", line: "Icons in round shapes", text: "Every icon on your phone, made of a few round shapes.", sign: "", made: SETS + 1, cut: MIDDLE },
    One { part: ICONS, id: "thread", name: "Thread", line: "Icons in fine lines", text: "Every icon on your phone, in one fine line with a dot.", sign: "", made: SETS, cut: MIDDLE },
];
const MAKER: &str = "Leanderlorenzo";

/// Their pictures, drawn by the applications themselves, 468 by 1040 (tools/osstore_pictures.py). What is in `stand-in` is drawn on the canvas,
/// until an application can.
const PICTURES: [(&str, &[u8]); 18] = [
    ("home", include_bytes!("ships/home.png")),
    ("icons/loop.png", include_bytes!("ships/loop.png")),
    ("icons/crayon.png", include_bytes!("ships/crayon.png")),
    ("icons/pebble.png", include_bytes!("ships/pebble.png")),
    ("icons/thread.png", include_bytes!("ships/thread.png")),
    ("own.control/hill.png", include_bytes!("ships/hill.png")),
    ("own.control/slim.png", include_bytes!("ships/slim.png")),
    ("own.violet/side.png", include_bytes!("ships/side.png")),
    ("own.violet/thumb.png", include_bytes!("ships/thumb.png")),
    ("own.violet/below.png", include_bytes!("ships/below.png")),
    ("own.side/called.png", include_bytes!("ships/called.png")),
    ("own.side/stays.png", include_bytes!("ships/stays.png")),
    ("own.text/black.png", include_bytes!("ships/black.png")),
    ("own.text/smoke.png", include_bytes!("ships/smoke.png")),
    // (stand-ins: Home, and what the canvas shows of the two)
    ("own.volume/side.png", include_bytes!("ships/volside.png")),
    ("own.volume/card.png", include_bytes!("ships/volcard.png")),
    ("own.keys/own.png", include_bytes!("ships/ownkeys.png")),
    ("own.keys/round.png", include_bytes!("ships/roundkeys.png")),
];
/// How wide the page of one shows its phone (points): as large as it has room for over the two keys and the line under them. (It was 234 while the keys stood side by side; its pictures have as many dots as that takes.)
pub const WIDE: f32 = 204.0;
/// What the name of a picture ends in where it is wanted that large.
const LARGE: &str = "+";

/// The icons that were there before the first set, to come back when the last one goes.
const BEFORE: &str = "/data/osstore.icons";
/// So many seconds something can be taken back at the phone's top edge. Home says it there (../../home/src/changed.rs).
const UNDO: u8 = 8;

impl One {
    fn at(&self) -> Ref {
        Ref { repo: format!("{}{}", PARTS[self.part].at, self.id), commit: String::new() }
    }
    fn sign(&self) -> String {
        if self.sign.is_empty() { format!("{}/home", self.id) } else { self.sign.into() }
    }
    fn form(&self) -> Form {
        Form::of(PARTS[self.part].key, self.id).expect("a form of it")
    }
    /// The phone has it from the start: it is no change, and is there whenever no other form of its part is.
    fn came(&self) -> bool {
        worn::parts().any(|p| p == (PARTS[self.part].key, self.id))
    }
}
/// Those that can be had: the look has their setting.
fn all() -> impl Iterator<Item = &'static One> {
    ALL.iter().filter(|o| Form::of(PARTS[o.part].key, o.id).is_some())
}
fn at(repo: &str) -> Option<&'static One> {
    all().find(|o| repo.strip_prefix(PARTS[o.part].at) == Some(o.id))
}
fn of_form(form: Form) -> Option<&'static One> {
    all().find(|o| PARTS[o.part].key == form.key && o.id == form.value)
}
fn part_of(repo: &str) -> Option<&'static Part> {
    PARTS.iter().find(|p| repo.starts_with(p.at))
}

/// Whether this is the address of one. (Of one that is no more, too: the Mac builds none of them.)
pub fn is(repo: &str) -> bool {
    part_of(repo).is_some() || gone(repo)
}
/// Whether that is a set of icons, or its picture.
pub fn icons(at: &str) -> bool {
    at.starts_with(PARTS[ICONS].at)
}
/// What the store had once and the phone has no more: what grew while Violet made something. (27 December, the owner, of the plant: "not needed".)
pub fn gone(repo: &str) -> bool {
    repo.starts_with("own.makes/")
}
/// What puts the one at this address on.
pub fn form(repo: &str) -> Option<Form> {
    at(repo).map(One::form)
}
/// Whether the one at this address is the phone's own.
pub fn came(repo: &str) -> bool {
    at(repo).is_some_and(One::came)
}
/// Where the line stands on its phone at first (`One::cut`).
pub fn cut(repo: &str) -> [f32; 2] {
    at(repo).map_or(MIDDLE, |o| o.cut)
}
/// What Violet is asked for by whoever wants one like it.
pub fn asks(repo: &str) -> Option<String> {
    Some(part_of(repo)?.asks.replace("NAME", at(repo)?.name))
}
/// Whether there is black on its picture where the line between yours and theirs is.
pub fn dark(repo: &str) -> bool {
    part_of(repo).is_some_and(|p| p.dark)
}

/// As the store has them. Nobody counts their stars or how often they were installed, so nothing is said of that.
pub fn items() -> Vec<Item> {
    let item = |o: &One| Item {
        name: o.name.into(),
        line: o.line.into(),
        text: o.text.into(),
        category: crate::data::CATEGORIES[PARTS[o.part].category].0.into(),
        part: PARTS[o.part].key.into(),
        sign: o.sign(),
        by: MAKER.into(),
        date: o.made,
        // (an icon set is a file of its own; the others are in the applications that draw them)
        size: if o.part == ICONS { sets::bytes(o.id) as u64 } else { 0 },
        picture: format!("{}.png", o.at().repo),
        repo: o.at().repo,
        checked: true,
        at_home: Some(o.part == ICONS),
        ..Item::default()
    };
    all().map(item).collect()
}

/// The picture of one, of the phone as it came ("home"), or of what a part shows then; it comes with the store.
pub fn picture(path: &str) -> Option<Picture> {
    let (name, large) = path.strip_suffix(LARGE).map_or((path, false), |name| (name, true));
    let raw = PICTURES.iter().find(|p| p.0 == name)?.1;
    if large { Picture::large(raw, WIDE) } else { pics::png(raw).map(Picture::ready) }
}
/// Whether that comes with the store.
pub fn brings(path: &str) -> bool {
    is(path) || path.trim_end_matches(LARGE) == "home"
}
/// The same picture for a page that shows it `WIDE` points wide, dot for dot. (Somebody else's has no more dots than 360 by 800.)
pub fn large(path: &str) -> String {
    if brings(path) { format!("{path}{LARGE}") } else { path.into() }
}

/// What is on the phone for good for each part: what the setting says, but for something that is only `tried`.
fn on(tried: Option<&Tried>) -> impl Iterator<Item = Form> + '_ {
    parts().filter_map(move |p| tried.filter(|t| t.form.key == p.key).map(|t| t.before).or_else(|| Form::on(p.key)))
}
/// Those that are on the phone and were not there from the start, as a system says of its changes.
pub fn kept(tried: Option<&Tried>) -> Vec<Kept> {
    let kept = |o: &One| Kept { at: o.at(), name: o.name.into(), line: o.line.into(), sign: o.sign(), part: PARTS[o.part].key.into(), ..Kept::default() };
    on(tried).filter_map(of_form).filter(|o| !o.came()).map(kept).collect()
}
/// What the phone shows for the part the one at `repo` is of, as it is now (`tried` is not counted): the picture of what is on, or of what it
/// came with. None: that is Home as it looks now (an icon set, with whatever else changes how Home looks).
pub fn shown(repo: &str, tried: Option<&Tried>) -> Option<String> {
    let part = part_of(repo).filter(|p| p.came != "home")?;
    let now = on(tried).find(|f| f.key == part.key).and_then(of_form).map(|o| format!("{}.png", o.at().repo));
    Some(now.unwrap_or_else(|| part.came.into()))
}

/// What of the things that come with the phone was on in a moment whose changes are `list`: a form for every part.
pub fn of(list: &[Change]) -> Vec<Form> {
    parts().map(|p| list.iter().rev().filter_map(|c| at(&c.0.repo)).find(|o| PARTS[o.part].key == p.key).map_or_else(|| before(p), One::form)).collect()
}
/// What of a list the Mac builds: none of these is a part of a system.
pub fn built(list: &[Change]) -> Vec<Change> {
    list.iter().filter(|c| !is(&c.0.repo)).cloned().collect()
}

/// What is there when nothing of the store's is on for this part.
fn before(p: &Part) -> Form {
    let own = worn::parts().find(|w| w.0 == p.key).expect("a part").1;
    let kept = (p.key == PARTS[ICONS].key).then(|| std::fs::read_to_string(BEFORE).unwrap_or_default()).map(|t| t.trim().to_string());
    kept.filter(|k| !sets::NAMES.contains(&k.as_str())).and_then(|k| Form::of(p.key, &k)).or_else(|| Form::of(p.key, own)).expect("its own form")
}
/// What is there once the one at `repo` is taken off.
pub fn without(repo: &str) -> Option<Form> {
    part_of(repo).map(before)
}

/// What is said when `form` is put on where there was `was`, or (`off`) what was there is taken off: that, with the way back, and what is said
/// once that was gone.
fn told(form: Form, was: Form, off: bool) -> Option<Word> {
    let (new, old) = (of_form(form), of_form(was));
    let said = match (new, old) {
        // (in two lines, as when it is put on: "At your thumb removed" was cut before its key)
        (_, Some(o)) if off => Say::note(o.name, "Removed").sign(&o.sign()).undo("Undo", UNDO),
        (Some(o), _) => Say::note(o.name, "On your phone").sign(&o.sign()).undo("Go back", UNDO),
        _ => return None,
    };
    let back = match old {
        Some(o) => Say::note(&format!("{} is back", o.name), "").sign(&o.sign()),
        None => PARTS.iter().find(|p| p.key == form.key).map(|p| Say::note(p.back.0, "").sign(p.back.1))?,
    };
    (form != was).then_some(Word::Put { before: was, said, back })
}

/// What was there before an icon set is written down: it comes back when the last of them goes.
fn note(form: Form, was: Form) {
    if form.key == PARTS[ICONS].key && sets::NAMES.contains(&form.value) && !sets::NAMES.contains(&was.value) {
        let _ = std::fs::write(BEFORE, was.value);
    }
}
fn was(form: Form, tried: Option<&Tried>) -> Option<Form> {
    on(tried).find(|f| f.key == form.key)
}

/// Put one on for the whole phone. `tells`: the phone says so at its top edge, with the way back; `off`: what is said is that the one that was on
/// is gone.
pub fn wear(form: Form, tells: bool, off: bool, tried: Option<&Tried>) {
    let Some(was) = was(form, tried) else { return };
    // (written down before: Home hears of the change at once)
    if let Some(word) = told(form, was, off).filter(|_| tells) {
        worn::tell(&word);
    }
    note(form, was);
    form.put_on();
}
/// It is put on until the phone is locked. Home does it, comes to the front so that one sees it, and says so at the top edge; what one sees elsewhere it leads to.
pub fn tries(repo: &str, tried: Option<&Tried>) {
    let Some(o) = at(repo) else { return };
    if let Some(was) = was(o.form(), tried) {
        note(o.form(), was);
    }
    worn::tell(&Word::Try { form: o.form(), name: o.name.into(), sign: o.sign() });
    look::again();
    let there = match PARTS[o.part].seen_in {
        "" => violet::sys("home") == "ok",
        app => faceplate::request_open(app).is_ok(),
    };
    if !there {
        println!("osstore: Home does not come to the front");
    }
}
/// What is tried stays, or goes: Home hears of it.
pub fn ends(stays: bool) {
    worn::tell(if stays { &Word::Stays } else { &Word::Goes });
    look::again();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(key: &str, value: &str) -> Form {
        Form::of(key, value).unwrap()
    }
    fn plain() {
        look::wear(look::settings_from(&[("form", "studio"), ("look", "Studio"), ("iconTheme", "rough")]));
    }

    #[test]
    fn each_of_them_is_in_the_store_with_its_own_sign_and_picture() {
        let all = items();
        assert_eq!(all.iter().map(|i| i.name.as_str()).filter(|n| *n != "Volume card").collect::<Vec<_>>(), ["Round keys", "Smoke", "Hill", "Slim", "At your thumb", "From below", "At the side", "Loop", "Crayon", "Pebble", "Thread"]);
        assert_eq!(all.iter().filter(|i| i.repo.starts_with("icons/")).filter_map(|i| form(&i.repo)).map(|f| f.value).collect::<Vec<_>>(), sets::NAMES, "every set of the phone");
        let mut signs = violet::Canvas::new(120, 120);
        for i in &all {
            assert!(i.name.chars().count() <= 24 && i.line.chars().count() <= 28 && i.text.chars().count() <= 400, "{}", i.name);
            assert!(sets::named(&i.sign).is_some() || violet::shop::parts::has_sign(&i.sign), "{}", i.sign);
            signs.fill(signs.bounds(), 0xFFFF_FFFF);
            violet::shop::parts::sign(&mut signs, &i.sign, 8.0, 8.0, 34.0, 9.0, true, 0xFF00_0000);
            assert!(signs.px.iter().any(|p| p & 0xFF < 60), "{} is drawn", i.sign);
            assert!(picture(&i.picture).is_some() && picture(&large(&i.picture)).is_some(), "{}", i.picture);
            assert!(i.stars == 0.0 && i.installs == 0 && i.checked && i.by == MAKER && !i.public(), "{i:?}");
            assert_eq!(i.size > 3_000, i.repo.starts_with("icons/"), "{}", i.name);
            assert!(form(&i.repo).is_some() && asks(&i.repo).unwrap().contains(&i.name));
        }
        for part in parts() {
            assert!(brings(part.came) && picture(part.came).is_some() && picture(&large(part.came)).is_some(), "{}", part.came);
            assert!(violet::shop::parts::has_sign(part.back.1), "{}", part.back.1);
            assert!(worn::parts().any(|w| w.0 == part.key));
        }
        assert!(picture("icons/none.png").is_none() && form("icons/none").is_none() && is("icons/none") && !is("ann/snow") && !is("control/slim"));
        assert_eq!((large("https://x/phone.png"), large("home")), ("https://x/phone.png".into(), "home+".into()));
    }

    #[test]
    fn of_each_part_one_is_on_and_taken_off_what_was_there_is_back() {
        let _look = look::hold_worn();
        plain();
        let names = |t: Option<&Tried>| kept(t).into_iter().map(|k| k.name).collect::<Vec<_>>();
        assert!(names(None).is_empty(), "what the phone came with is no change");
        assert!(came("own.control/hill") && !came("own.control/slim") && !came("icons/loop"));
        for (repo, now) in [("icons/loop", vec!["Loop"]), ("own.control/slim", vec!["Loop", "Slim"]), ("icons/thread", vec!["Thread", "Slim"]), ("own.violet/thumb", vec!["Thread", "Slim", "At your thumb"]), ("own.control/hill", vec!["Thread", "At your thumb"])] {
            wear(form(repo).unwrap(), false, false, None);
            assert_eq!(names(None), now, "{repo}");
        }
        assert_eq!(look::look().settings.look, "Studio", "the look stays the one it is");
        for repo in ["icons/thread", "own.violet/thumb"] {
            wear(without(repo).unwrap(), false, true, None);
        }
        assert_eq!((names(None), look::look().settings.get("iconTheme"), look::look().settings.get("violet")), (vec![], "rough", "side"));
        // what is only tried is not on the phone for good: what was there before still is
        wear(f("control", "slim"), false, false, None);
        look::put_on("iconTheme", "loop");
        let t = Tried { form: f("iconTheme", "loop"), before: f("iconTheme", "crayon"), name: "Loop".into(), sign: "loop/home".into() };
        assert_eq!((names(None), names(Some(&t))), (vec!["Loop".to_string(), "Slim".into()], vec!["Crayon".to_string(), "Slim".into()]));
        look::wear(look::Settings::default());
    }

    #[test]
    fn what_the_phone_shows_now_is_what_theirs_is_compared_with() {
        let _look = look::hold_worn();
        plain();
        let now = |repo: &str| shown(repo, None);
        assert_eq!((now("icons/loop"), now("own.control/slim").as_deref(), now("own.violet/thumb").as_deref()), (None, Some("own.control/hill.png"), Some("own.violet/side.png")));
        look::put_on("iconTheme", "pebble");
        look::put_on("control", "slim");
        assert_eq!((now("icons/loop"), now("own.control/hill").as_deref()), (None, Some("own.control/slim.png")));
        let t = Tried { form: f("control", "slim"), before: f("control", "hill"), name: "Slim".into(), sign: "pill".into() };
        assert_eq!(shown("own.control/slim", Some(&t)).as_deref(), Some("own.control/hill.png"), "while it is tried yours is what was there");
        look::wear(look::Settings::default());
    }

    /// (The owner, 27 December: "put 630 Smoke, one with the words, in the OS Store".) The menu over a word is black on every phone; whoever puts Smoke on has it like that everywhere at once, for that is one setting,
    /// and taken off it is black again. Nothing of it is seen on Home: tried it leads to Notes.
    #[test]
    fn smoke_is_put_on_with_one_setting_and_shown_where_there_are_words() {
        let _look = look::hold_worn();
        plain();
        let menu = || look::look().settings.get("textmenu");
        assert_eq!((menu(), shown("own.text/smoke", None).as_deref(), came("own.text/smoke")), ("black", Some("own.text/black.png"), false));
        wear(form("own.text/smoke").unwrap(), false, false, None);
        assert_eq!((menu(), kept(None).into_iter().map(|k| (k.name, k.line)).collect::<Vec<_>>()), ("smoke", vec![("Smoke".to_string(), "The text menu, see-through".to_string())]));
        wear(without("own.text/smoke").unwrap(), false, true, None);
        assert_eq!((menu(), kept(None).len()), ("black", 0));
        for part in &PARTS {
            assert!(part.seen_in.is_empty() || violet::phone::own_name(part.seen_in).is_some(), "{}", part.seen_in);
        }
        assert_eq!(part_of("own.text/smoke").map(|p| p.seen_in), Some("faceplate-notes"));
        look::wear(look::Settings::default());
    }

    /// (The owner, 28 December, of 790: "in its card can add to the OS store".) The volume in its card is one setting, `volume`: on a phone whose look has that it stands in the store, is put on and taken off like all the others; on one that
    /// has not, nobody is offered it, and nothing of the rest is another. Its pictures are there either way.
    #[test]
    fn the_volume_card_is_offered_where_the_phone_has_it() {
        let _look = look::hold_worn();
        plain();
        let (repo, has) = ("own.volume/card", look::OPTIONS.iter().any(|o| o.0 == "volume"));
        assert!(is(repo) && dark(repo) && ["own.volume/side.png", "own.volume/card.png"].iter().all(|p| brings(p) && picture(p).is_some() && picture(&large(p)).is_some()));
        assert!(violet::shop::parts::has_sign("volume") && ALL[1].name == "Volume card" && ALL.windows(2).all(|w| w[0].made > w[1].made), "what came last stands first");
        assert_eq!((form(repo).is_some(), items().iter().any(|i| i.repo == repo), Form::on("volume").map(|f| f.value)), (has, has, has.then_some("side")));
        if let Some(card) = form(repo) {
            assert_eq!((cut(repo), shown(repo, None).as_deref(), came(repo)), ([0.0, 0.5], Some("own.volume/side.png"), false), "all of the card is seen at first");
            wear(card, false, false, None);
            assert_eq!(kept(None).into_iter().map(|k| (k.name, k.line, k.sign)).collect::<Vec<_>>(), [("Volume card".to_string(), "Volume at the top".to_string(), "volume".to_string())]);
            wear(without(repo).unwrap(), false, true, None);
            assert_eq!((look::look().settings.text("volume").as_str(), kept(None).len()), ("side", 0));
        }
        look::wear(look::Settings::default());
    }

    /// (The owner, 28 December: "Is good: 896 Keyboard: one tone, larger letters and put 897 Keyboard: rounder, closer in the store".) The phone has its own; whoever puts Round keys on has them in every application at once, and taken off its
    /// own are back. Tried, they lead to Notes: nothing of them is seen on Home.
    #[test]
    fn round_keys_are_put_on_with_one_setting_and_shown_where_one_writes() {
        let _look = look::hold_worn();
        plain();
        let (repo, on) = ("own.keys/round", || look::look().settings.get("keyboard"));
        assert_eq!((on(), shown(repo, None).as_deref(), came(repo), ALL[0].name), ("own", Some("own.keys/own.png"), false, "Round keys"));
        wear(form(repo).unwrap(), false, false, None);
        assert_eq!((on(), kept(None).into_iter().map(|k| (k.name, k.line, k.sign)).collect::<Vec<_>>()), ("round", vec![("Round keys".to_string(), "A rounder keyboard".to_string(), "keyboard".to_string())]));
        wear(without(repo).unwrap(), false, true, None);
        assert_eq!((on(), kept(None).len(), part_of(repo).map(|p| p.seen_in)), ("own", 0, Some("faceplate-notes")));
        look::wear(look::Settings::default());
    }

    #[test]
    fn a_moment_says_what_was_on_for_each_part() {
        let c = |repo: &str| (Ref { repo: repo.into(), commit: String::new() }, String::new(), String::new());
        let values = |l: &[Change]| of(l).iter().map(|f| f.value).collect::<Vec<_>>();
        assert_eq!(values(&[])[..5], ["rough", "hill", "side", "called", "black"]);
        let list = [c("ann/snow"), c("icons/loop"), c("own.violet/thumb"), c("icons/none"), c("own.side/stays"), c("own.text/smoke")];
        assert_eq!(values(&list)[..5], ["loop", "hill", "thumb", "stays", "smoke"]);
        assert_eq!(built(&list).iter().map(|c| c.0.repo.as_str()).collect::<Vec<_>>(), ["ann/snow"], "none of them goes to the Mac");
    }

    #[test]
    fn the_top_edge_says_what_is_on_now_with_the_way_back() {
        use violet::top::What;
        let words = |s: &Say| match &s.what {
            What::Note { title, line, key, runs, .. } => (format!("{title}, {line}"), key.clone(), *runs, s.sign.clone()),
            _ => panic!("a message"),
        };
        let is = |a: &str, key: &str, sign: &str| (a.to_string(), key.to_string(), !key.is_empty(), sign.to_string());
        let put = |a: Form, b: Form, off: bool| match told(a, b, off) {
            Some(Word::Put { before, said, back }) => (before.value, words(&said), words(&back)),
            other => panic!("{other:?}"),
        };
        let icons = |v: &str| f("iconTheme", v);
        assert_eq!(put(icons("pebble"), icons("rough"), false), ("rough", is("Pebble, On your phone", "Go back", "pebble/home"), is("Your old icons are back, ", "", "home")));
        assert_eq!(put(icons("loop"), icons("pebble"), false).2, is("Pebble is back, ", "", "pebble/home"));
        assert_eq!(put(icons("rough"), icons("loop"), true), ("loop", is("Loop, Removed", "Undo", "loop/home"), is("Loop is back, ", "", "loop/home")));
        // the control center: both have a name, and taken off it says so
        assert_eq!(put(f("control", "slim"), f("control", "hill"), false), ("hill", is("Slim, On your phone", "Go back", "pill"), is("Hill is back, ", "", "pill")));
        assert_eq!(put(f("control", "hill"), f("control", "slim"), false).1, is("Hill, On your phone", "Go back", "pill"));
        assert_eq!(put(f("control", "hill"), f("control", "slim"), true).1, is("Slim, Removed", "Undo", "pill"));
        assert_eq!(put(f("violet", "thumb"), f("violet", "side"), false).2, is("Violet comes as before, ", "", "thumb"));
        assert_eq!(put(f("textmenu", "smoke"), f("textmenu", "black"), false), ("black", is("Smoke, On your phone", "Go back", "words"), is("Your text menu is back, ", "", "words")));
        assert!(told(icons("rough"), icons("rough"), true).is_none() && told(icons("loop"), icons("loop"), false).is_none(), "nothing changed");
    }

    /// (26 December, seen in the emulator: "At your thumb rem…".) A bar of the top edge has its sign, then the words from 100 on, in 14, and a key whose
    /// right end is at 312 and 10 clear of them (../../topedge/src/card.rs `WORDS_X`, `keys`, `ends`; draw.rs `cap_width`, `T14`). Whatever is put on
    /// where anything else of its part was, or taken off, and then taken back: both lines have room.
    #[test]
    fn nothing_is_cut_at_the_top_edge() {
        use violet::{faceplate::{Style, Typography}, top::What};
        let _look = look::hold_worn();
        plain();
        let f = Typography::load();
        let small = Style { mono: false, size: 14.0, line: 20.0, weight: 400, tracking_em: -0.006, uppercase: false };
        let mut said = 0;
        let mut fits = |s: &Say| {
            let What::Note { title, line, key, .. } = &s.what else { panic!("a message") };
            let ends = if key.is_empty() { 308.0 } else { 312.0 - (f.width(small, key) + 40.0).max(56.0).round() - 10.0 };
            for words in [title, line] {
                assert!(f.width(small, words) <= ends - 100.0, "{words}: {} of {}", f.width(small, words), ends - 100.0);
            }
            said += 1;
        };
        for one in all() {
            let part = &PARTS[one.part];
            let others = look::OPTIONS.iter().find(|o| o.0 == part.key).unwrap().1.iter().filter_map(|v| Form::of(part.key, v));
            for other in others.filter(|o| *o != one.form()) {
                for word in [told(one.form(), other, false), told(other, one.form(), false), told(other, one.form(), true)].into_iter().flatten() {
                    let Word::Put { said, back, .. } = word else { panic!() };
                    fits(&said);
                    fits(&back);
                }
            }
            // its name beside the camera, while it is tried and when it stays (../../home/src/changed.rs; topedge/src/card.rs `WORD_MOST`)
            assert!(f.width(small, one.name) <= 96.0, "{}", one.name);
        }
        assert!(said > 60, "{said}");
        look::wear(look::Settings::default());
    }
}
