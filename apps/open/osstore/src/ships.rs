//! What comes with the phone and stands in the store as every other change does, beside what people made: four icon sets, the control center
//! as a hill and as a slim one, Violet at one's thumb, the menu over a word like smoke, the volume in a card, a rounder keyboard, ivory pages, firm sliders, two batteries, a shade when she looks and her ring first. Each has a page, a picture of a phone with it, and a place in Time Machine. Only nothing has to be built for one: all of it is on the phone already, and one setting says which
//! form of a part is worn (violet::shop::worn). So Install puts it on at once, for the whole phone, and no Mac and no restart is needed. Of
//! each part one form is on at a time. The store never asks GitHub about them, and nobody counts their stars.
//!
//! (The owner, 25 December, of the icon sets: "so I can test the OS store with some things". 26 December: "a few ideas so the OS Store is not
//! as empty: bring in the control center variation, as main the one we have now, and then the one that is having space left and right", "as a
//! thing to download: the 503 variant of the agent". 27 December: "in the OS Store I don't want the card, I want the other variant available, with
//! more edge space, that we liked, like 391"; "the at your thumb is not really working, because I don't see the agent there"; and in the evening, of the menu over a word: "black, as it is, refined, default, and put
//! 630 Smoke, one with the words, in the OS Store". 28 December: "all variations we liked, put them in the OS Store so we have more variations there": what they liked once and the phone is not any more.)
use crate::data::{Item, Kept, Ref};
use crate::time::Part as Change;
use violet::{
    faceplate::{self, look, sets},
    shop::{
        page,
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
const PARTS: [Part; 18] = [
    Part { at: "icons/", key: "iconTheme", category: 0, came: "home", back: ("Your old icons are back", "home"), asks: "Make my own icon set out of NAME and change this: ", dark: false, seen_in: "" },
    Part { at: "own.control/", key: "control", category: 0, came: "own.control/hill.png", back: ("Your control center is back", "pill"), asks: "Make my own control center out of NAME and change this: ", dark: true, seen_in: "" },
    Part { at: "own.violet/", key: "violet", category: 2, came: "own.violet/side.png", back: ("Violet comes as before", "thumb"), asks: "Change where you sit on Home and how you open. Start from NAME and change this: ", dark: true, seen_in: "" },
    Part { at: "own.side/", key: "side", category: 2, came: "own.side/called.png", back: ("Nothing stays at the side", "edge"), asks: "Change how you stand at the side of the glass while you listen. Start from NAME and change this: ", dark: true, seen_in: "" },
    Part { at: "own.text/", key: "textmenu", category: 0, came: "own.text/black.png", back: ("Your text menu is back", "words"), asks: "Make my own text menu out of NAME and change this: ", dark: true, seen_in: "faceplate-notes" },
    Part { at: "own.volume/", key: "volume", category: 0, came: "own.volume/side.png", back: ("Volume is at the side again", "volume"), asks: "Make my own volume bar out of NAME and change this: ", dark: true, seen_in: "" },
    Part { at: "own.keys/", key: "keyboard", category: 0, came: "own.keys/own.png", back: ("Your keyboard is back", "keyboard"), asks: "Make my own keyboard out of NAME and change this: ", dark: false, seen_in: "faceplate-notes" },
    Part { at: "own.pages/", key: "pages", category: 0, came: "home", back: ("Your pages are white again", "look"), asks: "Make my own page colours out of NAME and change this: ", dark: false, seen_in: "" },
    Part { at: "own.sliders/", key: "sliders", category: 1, came: "own.sliders/weight.png", back: ("Your sliders swing again", "pill"), asks: "Change how my sliders move. Start from NAME and change this: ", dark: true, seen_in: "" },
    Part { at: "own.battery/", key: "battery", category: 0, came: "home", back: ("Your battery is back", "look"), asks: "Make my own battery sign out of NAME and change this: ", dark: false, seen_in: "" },
    Part { at: "own.sees/", key: "sees", category: 1, came: "own.sees/focus.png", back: ("Pages blur again", "motion"), asks: "Change what a page does when you look at it. Start from NAME and change this: ", dark: false, seen_in: "" },
    Part { at: "own.word/", key: "herword", category: 0, came: "own.side/called.png", back: ("Your word is first again", "words"), asks: "Change how your word stands at the top. Start from NAME and change this: ", dark: true, seen_in: "" },
    Part { at: "own.work/", key: "work", category: 1, came: "own.work/ring.png", back: ("Violet works as a ring again", "round"), asks: "Change what I see while you make an app. Start from NAME and change this: ", dark: false, seen_in: "" },
    Part { at: "own.lens/", key: "lens", category: 0, came: "own.lens/glass.png", back: ("Your glass is back", "lens"), asks: "Change what stands over my finger in a text. Start from NAME and change this: ", dark: false, seen_in: "faceplate-notes" },
    Part { at: "own.talk/", key: "talk", category: 0, came: "own.talk/left.png", back: ("Words begin at the left", "letters"), asks: "Change how your words stand while we talk. Start from NAME and change this: ", dark: true, seen_in: "" },
    Part { at: "own.store/", key: "osfront", category: 0, came: "own.store/all.png", back: ("Your store is back", "system"), asks: "Change the first page of my OS Store. Start from NAME and change this: ", dark: false, seen_in: "osstore" },
    Part { at: "own.button/", key: "button", category: 0, came: "own.button/plain.png", back: ("Violet\u{2019}s button is plain again", "round"), asks: "Change the button you sit in on Home. Start from NAME and change this: ", dark: false, seen_in: "" },
    Part { at: "own.words/", key: "words", category: 0, came: "own.words/plain.png", back: ("Words are plain again", "letters"), asks: "Change the words over my keyboard. Start from NAME and change this: ", dark: false, seen_in: "faceplate-notes" },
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
/// And the rest of that morning, all of it on one day, so what one sees at once stands before what is small. ("Pls all variations we liked put them in the OS Store so we have more variations there." "I like 436, a wide wave, … make that also
/// available in the OS Store.")
const LIKED: i64 = 1_798_455_600;
const ALL: [One; 28] = [
    One { part: 1, id: "wave", name: "Wave", line: "Control center, a wide wave", text: "The control center from side to side, and its lower edge one wide wave that runs out level at both sides. All that stands in it is as you know it.", sign: "pill", made: LIKED + 12, cut: MIDDLE },
    One { part: 7, id: "ivory", name: "Ivory", line: "Warm, light pages", text: "Pages in ivory and boxes a shade lighter, on Home and in every app. In the dark everything stays black, and in the morning it is ivory again.", sign: "look", made: LIKED + 11, cut: MIDDLE },
    One { part: 12, id: "flower", name: "Flower", line: "A hand-drawn flower grows", text: "While Violet makes an app for you a seed goes to work, drawn by hand: it peeps out, looks round, jumps up, stretches its leaves and holds its breath. When your app is done it bursts into bloom. You see it on Home, at the top and on her page.", sign: "sprout", made: LIKED + 10, cut: [0.0, 0.5] },
    One { part: 12, id: "blossom", name: "Blossom", line: "A hand-drawn bud opens", text: "While Violet makes an app for you a bud opens, drawn by hand, and turns its face to you. In full bloom your app is done. You see it on Home, at the top and on her page.", sign: "sprout", made: LIKED + 9, cut: [0.0, 0.5] },
    One { part: 12, id: "dots", name: "Dots", line: "Dots draw your new app", text: "While Violet makes an app for you the dots leave her ring one by one and set down as the outline of the app. How far that is closed is how far she is.", sign: "dots", made: LIKED + 8, cut: [0.0, 0.5] },
    One { part: 14, id: "middle", name: "In the middle", line: "Talk with centered words", text: "While you talk to Violet every line stands in the middle of the screen, and glides a little as the next word comes.", sign: "letters", made: LIKED + 7, cut: [0.0, 0.5] },
    One { part: 10, id: "shade", name: "A shade", line: "The page darkens, no blur", text: "When Violet begins to listen, or looks at a page, the page gets a little darker for a moment. It is not blurred.", sign: "motion", made: LIKED + 6, cut: MIDDLE },
    One { part: 11, id: "ring", name: "Ring first", line: "Violet\u{2019}s ring, then her word", text: "At the top Violet\u{2019}s ring stands before the camera and her word behind it: Listening, Thinking, Building.", sign: "round", made: LIKED + 5, cut: [0.0, 0.5] },
    One { part: 13, id: "letter", name: "Plain lens", line: "Large letters, no glass", text: "Move an end of marked text, and the words under your finger stand over it, large, on plain grey and not under glass. Touch a word twice, then pull a black dot.", sign: "lens", made: LIKED + 4, cut: [0.0, 0.5] },
    One { part: 16, id: "lit", name: "Her own light", line: "Violet lights her button", text: "Violet\u{2019}s ring lights the black button it sits in, and the light goes round with it. You see it at the foot of Home, if you have At your thumb. Touch the button and it gets brighter.", sign: "round", made: LIKED + 3, cut: [0.0, 0.5] },
    One { part: 8, id: "firm", name: "Firm sliders", line: "Sliders that do not swing", text: "Volume, brightness and every other slider go where you leave them and stand there. At their ends they stop, and nothing gives.", sign: "pill", made: LIKED + 2, cut: MIDDLE },
    One { part: 9, id: "both", name: "Small bolt", line: "Number stays while charging", text: "The battery keeps its number while it charges, with a small bolt beside it.", sign: "look", made: LIKED + 1, cut: [0.0, 0.5] },
    One { part: 9, id: "plain", name: "Plain battery", line: "No number in it", text: "The battery at the top without its number. How full it is you still see, and while it charges the bolt is there as ever.", sign: "look", made: LIKED, cut: [0.0, 0.5] },
    One { part: 15, id: "wall", name: "Wall", line: "The OS Store, three across", text: "The first page of the OS Store has three phones beside each other and only their names under them, so you see twice as many at once.", sign: "system", made: LIKED - 1, cut: MIDDLE },
    One { part: 15, id: "parts", name: "By part", line: "The OS Store in groups", text: "The first page of the OS Store begins with your phone as it is now. Under it stands what you can change, part by part: the control center, the icons, Violet, the keyboard.", sign: "system", made: LIKED - 2, cut: MIDDLE },
    One { part: 17, id: "liquid", name: "Liquid words", line: "See what a space will write", text: "As you type, the edge of the keyboard sinks round the word a space will write, in the color of the keys. Slide along the words and it follows your finger. Press space, and the word goes up into your text.", sign: "letters", made: LIKED - 3, cut: [0.0, 0.5] },
    One { part: 6, id: "round", name: "Round keys", line: "A rounder keyboard", text: "The keys of the keyboard are rounder, a little larger and closer to each other. Touch the text of a note to see them.", sign: "keyboard", made: KEYS, cut: MIDDLE },
    One { part: 5, id: "card", name: "Volume card", line: "Volume at the top", text: "The volume shows itself in a card at the top of the screen, and not at the side by its keys. Press a volume key to see it.", sign: "volume", made: CARD, cut: [0.0, 0.5] },
    One { part: 4, id: "smoke", name: "Smoke", line: "The text menu, see-through", text: "The menu over a word is like dark glass: what lies under it shows through. Touch a word twice to see it.", sign: "words", made: LATE, cut: MIDDLE },
    One { part: 1, id: "hill", name: "Hill", line: "Control center, side to side", text: "The control center as Violet comes with it: from side to side, and its lower edge one soft hill.", sign: "pill", made: NEW + 4, cut: MIDDLE },
    One { part: 1, id: "slim", name: "Slim", line: "A narrow control center", text: "The control center with room at both sides. Pull on it, and it becomes all of the screen, and Violet.", sign: "pill", made: NEW + 3, cut: MIDDLE },
    One { part: 2, id: "thumb", name: "At your thumb", line: "Violet at the foot of Home", text: "Violet sits at the foot of Home, right at your thumb. Touch her and slide to Talk, Build, Mod or Other. In an app you hold the side key.", sign: "thumb", made: NEW + 2, cut: [0.0, 0.5] },
    One { part: 2, id: "below", name: "From below", line: "Pull Violet up on Home", text: "On Home, swipe up from the lower edge. Violet comes up with your finger, and you slide on to Talk, Build, Mod or Other. In an app you hold the side key.", sign: "gesture", made: NEW + 1, cut: [0.0, 0.5] },
    One { part: 3, id: "stays", name: "At the side", line: "Violet stays at the side", text: "While Violet listens her black stays at the side, by the side key, wherever you called her. Pull on it and her page opens, push it back and she goes.", sign: "edge", made: NEW, cut: MIDDLE },
    One { part: ICONS, id: "loop", name: "Loop", line: "Icons in one thin line", text: "Every icon on your phone, each drawn in one go with a small loop where the line turns.", sign: "", made: SETS + 3, cut: MIDDLE },
    One { part: ICONS, id: "crayon", name: "Crayon", line: "Icons in thick crayon", text: "Every icon on your phone, drawn with a thick crayon.", sign: "", made: SETS + 2, cut: MIDDLE },
    One { part: ICONS, id: "pebble", name: "Pebble", line: "Icons in round shapes", text: "Every icon on your phone, made of a few round shapes.", sign: "", made: SETS + 1, cut: MIDDLE },
    One { part: ICONS, id: "thread", name: "Thread", line: "Icons in fine lines", text: "Every icon on your phone, in one fine line with a dot.", sign: "", made: SETS, cut: MIDDLE },
];
const MAKER: &str = "Leanderlorenzo";

/// Their pictures, drawn by the applications themselves, 408 by 907, dot for dot what a page shows (tools/osstore_pictures.py). What is in `stand-in` is drawn on the canvas,
/// until an application can.
const PICTURES: [(&str, &[u8]); 42] = [
    ("home", include_bytes!("ships/home.png")),
    ("icons/loop.png", include_bytes!("ships/loop.png")),
    ("icons/crayon.png", include_bytes!("ships/crayon.png")),
    ("icons/pebble.png", include_bytes!("ships/pebble.png")),
    ("icons/thread.png", include_bytes!("ships/thread.png")),
    ("own.control/hill.png", include_bytes!("ships/hill.png")),
    ("own.control/slim.png", include_bytes!("ships/slim.png")),
    ("own.control/wave.png", include_bytes!("ships/wave.png")),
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
    ("own.pages/ivory.png", include_bytes!("ships/ivory.png")),
    ("own.sliders/weight.png", include_bytes!("ships/weight.png")),
    ("own.sliders/firm.png", include_bytes!("ships/firm.png")),
    ("own.battery/plain.png", include_bytes!("ships/plain.png")),
    ("own.battery/both.png", include_bytes!("ships/both.png")),
    ("own.sees/focus.png", include_bytes!("ships/focus.png")),
    ("own.sees/shade.png", include_bytes!("ships/shade.png")),
    ("own.word/ring.png", include_bytes!("ships/ringfirst.png")),
    ("own.work/ring.png", include_bytes!("ships/ring.png")),
    ("own.work/flower.png", include_bytes!("ships/flower.png")),
    ("own.work/blossom.png", include_bytes!("ships/blossom.png")),
    ("own.work/dots.png", include_bytes!("ships/dots.png")),
    ("own.lens/glass.png", include_bytes!("ships/glass.png")),
    ("own.lens/letter.png", include_bytes!("ships/letter.png")),
    ("own.talk/left.png", include_bytes!("ships/left.png")),
    ("own.talk/middle.png", include_bytes!("ships/middle.png")),
    ("own.store/all.png", include_bytes!("ships/storeall.png")),
    ("own.store/wall.png", include_bytes!("ships/storewall.png")),
    ("own.store/parts.png", include_bytes!("ships/storeparts.png")),
    ("own.button/plain.png", include_bytes!("ships/plainbutton.png")),
    ("own.button/lit.png", include_bytes!("ships/litbutton.png")),
    ("own.words/plain.png", include_bytes!("ships/plainwords.png")),
    ("own.words/liquid.png", include_bytes!("ships/liquidwords.png")),
];
/// How wide the page of one shows its phone (points): as large as it has room for over the two keys and the line under them. (Its pictures have as many dots as that takes and no more: tools/osstore_pictures.py `SIZE`.)
pub const WIDE: f32 = 204.0;
/// What the name of a picture ends in where it is wanted that large; only as small as a list shows it, two across and three; and where it is the owner's own phone that wears it, which may stand on a page beside the look itself.
pub const LARGE: &str = "+";
pub const TWO: &str = "~";
pub const THREE: &str = "-";
pub const YOURS: &str = "=";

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
    // (which it is first, and only of that one whether it can be had: a page asks this of every look, in every picture of a movement)
    ALL.iter().find(|o| repo.strip_prefix(PARTS[o.part].at) == Some(o.id)).filter(|o| Form::of(PARTS[o.part].key, o.id).is_some())
}
fn of_form(form: Form) -> Option<&'static One> {
    all().find(|o| PARTS[o.part].key == form.key && o.id == form.value)
}
fn part_of(repo: &str) -> Option<&'static Part> {
    PARTS.iter().find(|p| repo.starts_with(p.at))
}

/// Whether this is the address of one. (Of one that is no more, too: the Mac builds none of them.)
pub fn is(repo: &str) -> bool {
    part_of(repo).is_some() || gone(repo) || repo.starts_with(CONTROLS)
}
/// The control center as somebody has put it together: its address says what stands in it (violet::shop::worn `CONTROLS`). It is no look of the store's and has no page; it is among what is on the phone, and Time Machine puts it back.
const CONTROLS: &str = "own.controls/";
fn arranged() -> Option<Kept> {
    let now = Form::on(worn::CONTROLS).filter(|f| f.value != look::USUAL)?;
    Some(Kept { at: Ref { repo: format!("{CONTROLS}{}", now.value), commit: String::new() }, name: "Your controls".into(), line: "What stands in the control center".into(), sign: "pill".into(), part: worn::CONTROLS.into(), ..Kept::default() })
}
/// As the phone comes.
fn usual() -> Form {
    Form::of(worn::CONTROLS, look::USUAL).expect("the usual one")
}
/// Whether that is a set of icons, or its picture.
pub fn icons(at: &str) -> bool {
    at.starts_with(PARTS[ICONS].at)
}
/// What the store had once and the phone has no more: what grew while Violet made something. (27 December, the owner, of the plant: "not needed"; 28 December, of the text menu as a liquid: "not a fan of". Whoever has that on gets the phone's own back: faceplate/look.rs `WITHDRAWN`. And clear pages: nothing is out of focus where a page ends any more, on any phone, so it was no other form.)
pub fn gone(repo: &str) -> bool {
    repo.starts_with("own.makes/") || matches!(repo, "own.text/liquid" | "own.edges/clear")
}
/// What puts the one at this address on.
pub fn form(repo: &str) -> Option<Form> {
    match repo.strip_prefix(CONTROLS) {
        Some(what) => Form::of(worn::CONTROLS, what),
        None => at(repo).map(One::form),
    }
}
/// Whether the one at this address is the phone's own.
pub fn came(repo: &str) -> bool {
    // (looked up once: a page asks it of every look it shows, in every picture)
    static CAME: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    CAME.get_or_init(|| all().filter(|o| o.came()).map(|o| o.at().repo).collect()).iter().any(|r| r == repo)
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
        at_home: Some(PARTS[o.part].came == "home"),
        ..Item::default()
    };
    all().map(item).collect()
}

/// The picture of one, of the phone as it came ("home"), or of what a part shows then; it comes with the store.
pub fn picture(path: &str) -> Option<Picture> {
    let (name, size) = sized(path);
    let raw = PICTURES.iter().find(|p| p.0 == name)?.1;
    made(raw, size)
}
/// One out of a PNG, as large as the end of its name says.
pub fn made(raw: &[u8], size: &str) -> Option<Picture> {
    match size {
        LARGE => Picture::large(raw, WIDE),
        THREE => Picture::listed(raw, page::THREE),
        TWO | YOURS => Picture::listed(raw, page::TWO),
        _ => pics::png(raw).map(Picture::ready),
    }
}
/// Whose picture it is, and what its name ends in.
pub fn sized(path: &str) -> (&str, &str) {
    let end = [LARGE, TWO, THREE, YOURS].into_iter().find(|end| path.ends_with(end)).map_or(path.len(), |end| path.len() - end.len());
    path.split_at(end)
}
/// The file of one of them.
#[cfg(test)]
pub fn raw(name: &str) -> &'static [u8] {
    PICTURES.iter().find(|p| p.0 == name).unwrap().1
}
/// Whether that comes with the store.
pub fn brings(path: &str) -> bool {
    is(path) || sized(path).0 == "home"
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
    on(tried).filter_map(of_form).filter(|o| !o.came()).map(kept).chain(arranged()).collect()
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
    let controls = list.iter().rev().filter(|c| c.0.repo.starts_with(CONTROLS)).find_map(|c| form(&c.0.repo)).unwrap_or_else(usual);
    parts().map(|p| list.iter().rev().filter_map(|c| at(&c.0.repo)).find(|o| PARTS[o.part].key == p.key).map_or_else(|| before(p), One::form)).chain([controls]).collect()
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
    if repo.starts_with(CONTROLS) { Some(usual()) } else { part_of(repo).map(before) }
}

/// What is said when `form` is put on where there was `was`, or (`off`) what was there is taken off: that, with the way back, and what is said
/// once that was gone.
fn told(form: Form, was: Form, off: bool) -> Option<Word> {
    if form.key == worn::CONTROLS {
        let (line, key) = if off { ("Removed", "Undo") } else { ("On your phone", "Go back") };
        let (said, back) = (Say::note("Your controls", line).sign("pill").undo(key, UNDO), Say::note("Your controls are back", "").sign("pill"));
        return (form != was).then_some(Word::Put { before: was, said, back });
    }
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
    if form.key == worn::CONTROLS {
        return Form::on(form.key);
    }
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
        // (the store itself: it goes back to its first page as soon as that is another, main.rs)
        "osstore" => true,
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
        assert_eq!(all.iter().map(|i| i.name.as_str()).filter(|n| *n != "Volume card").collect::<Vec<_>>(), ["Wave", "Ivory", "Flower", "Blossom", "Dots", "In the middle", "A shade", "Ring first", "Plain lens", "Her own light", "Firm sliders", "Small bolt", "Plain battery", "Wall", "By part", "Liquid words", "Round keys", "Smoke", "Hill", "Slim", "At your thumb", "From below", "At the side", "Loop", "Crayon", "Pebble", "Thread"]);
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
        // (a page shows them dot for dot, and the Mac app, which carries them, gets no dot more: tools/osstore_pictures.py `SIZE`)
        for (name, png) in PICTURES {
            let dots = [16, 20].map(|at| u32::from_be_bytes(png[at..at + 4].try_into().unwrap()));
            assert_eq!(dots, [WIDE, violet::shop::pics::tall(WIDE)].map(|v| (v * violet::faceplate::SCALE).round() as u32), "{name}");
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
        // (Liquid was one more of the same part for a morning: "not a fan of, don't want these". Whoever still has it on has the phone's own, and nothing says a word of it; in Time Machine it is no change)
        for (key, value) in [("textmenu", "smoke"), ("textmenu", "liquid")] {
            look::wear(look::settings_from(&[("form", "studio"), ("look", "Studio"), (key, value)]));
            assert_eq!((menu(), kept(None).len()), if value == "smoke" { ("smoke", 1) } else { ("black", 0) });
        }
        assert!(gone("own.text/liquid") && is("own.text/liquid") && form("own.text/liquid").is_none() && picture("own.text/liquid.png").is_none() && !items().iter().any(|i| i.repo == "own.text/liquid"));
        // (clear pages as well: a phone that has them on, or in its Time Machine, is as every phone, and the Mac is asked for nothing)
        assert!(gone("own.edges/clear") && is("own.edges/clear") && form("own.edges/clear").is_none() && without("own.edges/clear").is_none() && !items().iter().any(|i| i.repo == "own.edges/clear"));
        assert!(built(&[(Ref { repo: "own.edges/clear".into(), commit: String::new() }, String::new(), String::new())]).is_empty());
        assert!(of(&[(Ref { repo: "own.text/liquid".into(), commit: String::new() }, String::new(), String::new())]).iter().any(|f| (f.key, f.value) == ("textmenu", "black")));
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
        assert!(violet::shop::parts::has_sign("volume") && ALL.windows(2).all(|w| w[0].made > w[1].made), "what came last stands first");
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
        assert_eq!((on(), shown(repo, None).as_deref(), came(repo)), ("own", Some("own.keys/own.png"), false));
        wear(form(repo).unwrap(), false, false, None);
        assert_eq!((on(), kept(None).into_iter().map(|k| (k.name, k.line, k.sign)).collect::<Vec<_>>()), ("round", vec![("Round keys".to_string(), "A rounder keyboard".to_string(), "keyboard".to_string())]));
        wear(without(repo).unwrap(), false, true, None);
        assert_eq!((on(), kept(None).len(), part_of(repo).map(|p| p.seen_in)), ("own", 0, Some("faceplate-notes")));
        look::wear(look::Settings::default());
    }

    /// (The owner, 28 December, of the button at the foot of Home: "it feels a bit 2D flat".) Her own light is off until somebody puts it on; that and taking it off changes this one setting and nothing else, least of all the way she sits there.
    #[test]
    fn her_button_is_lit_with_one_setting_of_its_own() {
        let _look = look::hold_worn();
        plain();
        look::put_on("violet", "thumb");
        let (repo, on) = ("own.button/lit", || (look::look().is("button", "lit"), look::look().is("violet", "thumb")));
        assert_eq!((on(), shown(repo, None).as_deref(), came(repo), without(repo)), ((false, true), Some("own.button/plain.png"), false, Some(f("button", "plain"))));
        let has = kept(None).len();
        wear(form(repo).unwrap(), false, false, None);
        assert!(on() == (true, true) && kept(None).len() == has + 1 && kept(None).iter().any(|k| k.name == "Her own light"));
        wear(without(repo).unwrap(), false, true, None);
        assert!(on() == (false, true) && kept(None).len() == has);
        look::wear(look::Settings::default());
    }

    /// (The owner, 28 December, of the word a space writes: "use our liquid design but in the color of the keyboard tones".) It is off until somebody puts it on; that and taking it off changes this one setting, and the keyboard stays the one it is.
    #[test]
    fn the_words_over_the_keys_lie_in_liquid_with_one_setting_of_its_own() {
        let _look = look::hold_worn();
        plain();
        look::put_on("keyboard", "round");
        let (repo, on) = ("own.words/liquid", || (look::look().is("words", "liquid"), look::look().is("keyboard", "round")));
        assert_eq!((on(), shown(repo, None).as_deref(), came(repo), without(repo)), ((false, true), Some("own.words/plain.png"), false, Some(f("words", "plain"))));
        let has = kept(None).len();
        wear(form(repo).unwrap(), false, false, None);
        assert!(on() == (true, true) && kept(None).len() == has + 1 && kept(None).iter().any(|k| k.name == "Liquid words"));
        wear(without(repo).unwrap(), false, true, None);
        assert!(on() == (false, true) && kept(None).len() == has);
        look::wear(look::Settings::default());
    }

    /// (The owner, 28 December: "I don't want the flower as the base … I want our well designed, not wobbly ring".) An app that is made is Violet's ring on every phone. Her dots (752), a flower that grows and a blossom that opens (both drawn anew
    /// that evening: "a beautiful, hand-drawn Zeitraffer") can be had: whoever puts one on sees it everywhere at once, for whatever shows such an app asks one place (faceplate/made.rs), and taken off, her ring is back.
    #[test]
    fn what_one_sees_while_she_works_is_put_on_with_one_setting() {
        use violet::faceplate::made::{self, Form as Size, Made, What};
        let _look = look::hold_worn();
        plain();
        // (they make the outline of a tile, which reaches further into the corners than a ring; and nothing stands in the middle of either)
        let drawn = || {
            let (mut large, mut small) = (violet::Canvas::new(240, 240), violet::Canvas::new(240, 240));
            Made::at(What::App, Size::Large, 100.0, 1.0).draw(&mut large, 60.0, 60.0, 100.0, 0xFFFF_FFFF);
            made::small(&mut small, (60.0, 60.0), 100.0, What::App, 1.0, 5.0, 0xFFFF_FFFF);
            [large, small].map(|cv| {
                assert!((90..150).all(|y| (90..150).all(|x| cv.get(x, y) & 0xFF < 60)));
                (0..240 * 240).filter(|i: &i32| cv.get(i % 240, i / 240) & 0xFF > 60).map(|i| (i % 240 - 120).abs().min((i / 240 - 120).abs())).max().unwrap()
            })
        };
        let (repo, ring) = ("own.work/dots", drawn());
        assert_eq!((shown(repo, None).as_deref(), came(repo), without(repo)), (Some("own.work/ring.png"), false, Some(f("work", "ring"))));
        wear(form(repo).unwrap(), false, false, None);
        let dots = drawn();
        assert_eq!(kept(None).into_iter().map(|k| k.name).collect::<Vec<_>>(), ["Dots"]);
        assert!(dots.iter().zip(ring).all(|(d, r)| *d > r + 2), "{ring:?} {dots:?}");
        wear(without(repo).unwrap(), false, true, None);
        assert_eq!((drawn(), kept(None).len()), (ring, 0));
        // (a flower has her heart where a ring has nothing; the two are not the same one; and nothing of it is there once it is taken off)
        let sums = |share: f32| {
            let (mut large, mut small) = (violet::Canvas::new(240, 240), violet::Canvas::new(240, 240));
            Made::at(What::App, Size::Large, 100.0, share).draw(&mut large, 60.0, 60.0, 100.0, 0xFFFF_FFFF);
            made::small(&mut small, (60.0, 60.0), 100.0, What::App, share, 5.0, 0xFFFF_FFFF);
            [large, small].map(|cv| cv.px.iter().map(|p| u64::from(p & 0xFF)).sum::<u64>())
        };
        let mut all = vec![sums(1.0)];
        for (id, name) in [("flower", "Flower"), ("blossom", "Blossom")] {
            let repo = format!("own.work/{id}");
            assert_eq!((shown(&repo, None).as_deref(), came(&repo), without(&repo)), (Some("own.work/ring.png"), false, Some(f("work", "ring"))));
            wear(form(&repo).unwrap(), false, false, None);
            assert!(made::flower() && kept(None).into_iter().map(|k| k.name).collect::<Vec<_>>() == [name]);
            assert!(sums(0.1).iter().zip(sums(1.0)).all(|(young, bloom)| *young > 0 && young * 2 < bloom), "it has grown");
            all.push(sums(1.0));
            wear(without(&repo).unwrap(), false, true, None);
            assert!(!made::flower() && sums(1.0) == all[0]);
        }
        assert!(all[0] != all[1] && all[1] != all[2] && all[0] != all[2]);
        look::wear(look::Settings::default());
    }

    /// What a phone keeps in its settings (`fp.*`), and what it asks of them: the runtime's own rules for a value (one word, at most 64 letters: runtime/open/device.rs `sys_set`).
    #[derive(Default, Clone, PartialEq, Debug)]
    struct Stored(std::collections::BTreeMap<String, String>);
    impl Stored {
        fn sys(&mut self, c: &str) -> String {
            let words: Vec<&str> = c.split_whitespace().collect();
            match words[..] {
                ["set", key, value] if value.len() <= 64 => {
                    self.0.insert(key.into(), value.into());
                    "ok".into()
                }
                ["get", key] => self.0.get(key).cloned().unwrap_or_else(|| "error".into()),
                ["get-prefix", with] => self.0.iter().filter(|(k, _)| k.starts_with(with)).map(|(k, v)| format!("{k}={v}\n")).collect(),
                _ => panic!("{c}"),
            }
        }
        /// It is put on, by an application that wears what `drawn` makes of the settings.
        fn puts(&mut self, form: Form) {
            let worn = look::read_by(&mut |c| self.sys(c));
            drop(look::put_on_by(worn, form.key, form.value, &mut |c| self.sys(c)));
        }
        /// The phone starts again, and this is what it wears.
        fn starts(&mut self) -> look::Settings {
            let was = self.clone();
            let worn = look::read_by(&mut |c| self.sys(c));
            assert_eq!(*self, was, "a start changes nothing");
            worn
        }
    }

    /// (The owner, 28 December: "all variations we liked, put them in the OS Store".) Each one of them is real: put on, by day or at night, it is another setting, and the phone that starts again still has it and nothing else that
    /// is another; taken off, everything is as it was before, to the letter. So it is with all of them on at once.
    #[test]
    fn each_of_them_is_put_on_taken_off_and_outlives_a_restart_by_day_and_at_night() {
        let _look = look::hold_worn();
        look::wear(look::settings_from(look::PHONE_BASE));
        for (when, more) in [("by day", &[][..]), ("at night", &[("appearance", "dark"), ("ground", "950"), ("box", "850"), ("day", "studio_theme_theme")])] {
            let mut phone = Stored::default();
            for (key, value) in look::PHONE_BASE.iter().chain(more).chain(&[("v", "21")]) {
                phone.sys(&format!("set fp.{key} {value}"));
            }
            // (each has been the phone's own once: then it is stored, and not only what nobody said)
            parts().filter_map(|p| without(p.at)).for_each(|own| {
                phone.sys(&format!("set fp.{} {}", own.key, own.value));
            });
            let (first, plain) = (phone.clone(), phone.starts());
            for one in all() {
                let (form, own) = (one.form(), without(&one.at().repo).unwrap());
                phone.puts(form);
                let worn = phone.starts();
                assert_eq!(worn.get(form.key), form.value, "{} {when}", one.name);
                assert_eq!(worn == plain, one.came(), "{} {when}: it is another phone, if it is not the phone's own", one.name);
                for part in parts().filter(|p| p.key != form.key) {
                    assert_eq!(worn.get(part.key), plain.get(part.key), "{} {when}: nothing of {}", one.name, part.key);
                }
                assert_eq!((worn.look.as_str(), worn.dark_appearance()), (plain.look.as_str(), plain.dark_appearance()), "{} {when}", one.name);
                phone.puts(own);
                assert_eq!(phone, first, "{} {when}: and off", one.name);
            }
            let last: Vec<&One> = parts().filter_map(|p| all().filter(|o| PARTS[o.part].key == p.key && !o.came()).last()).collect();
            last.iter().for_each(|o| phone.puts(o.form()));
            let worn = phone.starts();
            assert!(last.len() == parts().count() && last.iter().all(|o| worn.get(PARTS[o.part].key) == o.id), "all at once {when}");
            last.iter().for_each(|o| phone.puts(without(&o.at().repo).unwrap()));
            assert_eq!(phone, first, "and all off {when}");
            // (what somebody has put into the control center, which is none of these: stored, read by the phone that starts, and gone again)
            phone.puts(form("own.controls/w+nd-L-S").unwrap());
            let worn = phone.starts();
            assert!(worn.controls == "w+nd-L-S" && worn != plain && plain.controls == look::USUAL, "{when}");
            phone.puts(without("own.controls/w+nd-L-S").unwrap());
            assert!(phone.starts() == plain, "{when}");
        }
        look::wear(look::Settings::default());
    }

    /// Ivory is the one whose picture is Home, and it is compared with Home as it is. Firm sliders are felt by the next finger.
    #[test]
    fn ivory_and_firm_sliders_are_what_they_say() {
        let _look = look::hold_worn();
        plain();
        look::wear(look::settings_from(look::PHONE_BASE));
        // (what every application that is drawn on white has for its white, this store too: `look::by_day`)
        let ground = || look::of_day(0xFFFF_FFFF) & 0xFF_FFFF;
        let item = items().into_iter().find(|i| i.repo == "own.pages/ivory").unwrap();
        assert!(item.shows_home() && shown(&item.repo, None).is_none() && ground() == 0xFF_FFFF);
        wear(form(&item.repo).unwrap(), false, false, None);
        assert_eq!((ground(), look::look().ground.chassis & 0xFF_FFFF, look::look().boxes.key & 0xFF_FFFF), (0xE0_DFD8, 0xE0_DFD8, 0xF3_F2ED), "the owner's picture of it");
        wear(without(&item.repo).unwrap(), false, true, None);
        assert_eq!((ground(), look::look().settings.clone()), (0xFF_FFFF, look::settings_from(look::PHONE_BASE)));
        // a line pulled past its end, before and after
        use violet::faceplate::slider::{Slider, LINE};
        let gives = |s: &mut Slider| {
            s.down(100.0);
            s.pull(150.0);
            // (what stands beside it keeps its place: the line itself gets longer)
            let out = s.stretch()[1];
            s.up(0.0);
            for _ in 0..120 {
                s.step(1.0 / 60.0, false);
            }
            out
        };
        let (mut line, repo) = (Slider::new(LINE, 226.0, 0, 1.0), "own.sliders/firm");
        assert!(gives(&mut line) > 2.0 && shown(repo, None).as_deref() == Some("own.sliders/weight.png"));
        wear(form(repo).unwrap(), false, false, None);
        assert_eq!(gives(&mut line), 0.0);
        wear(without(repo).unwrap(), false, true, None);
        assert!(gives(&mut line) > 2.0);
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
