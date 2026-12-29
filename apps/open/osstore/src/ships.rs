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
    keyboard::boards,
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
const PARTS: [Part; 19] = [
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
    Part { at: "own.behind/", key: "behind", category: 1, came: "own.control/hill.png", back: ("Pages stay sharp again", "motion"), asks: "Change what a page does while something is over it. Start from NAME and change this: ", dark: false, seen_in: "" },
    Part { at: "own.word/", key: "herword", category: 0, came: "own.side/called.png", back: ("Your word is first again", "words"), asks: "Change how your word stands at the top. Start from NAME and change this: ", dark: true, seen_in: "" },
    Part { at: "own.work/", key: "work", category: 1, came: "own.work/ring.png", back: ("Violet works as a ring again", "round"), asks: "Change what I see while you make an app. Start from NAME and change this: ", dark: false, seen_in: "" },
    Part { at: "own.lens/", key: "lens", category: 0, came: "own.lens/glass.png", back: ("Your glass is back", "lens"), asks: "Change what stands over my finger in a text. Start from NAME and change this: ", dark: false, seen_in: "faceplate-notes" },
    Part { at: "own.talk/", key: "talk", category: 0, came: "own.talk/middle.png", back: ("Words stand in the middle", "letters"), asks: "Change how your words stand while we talk. Start from NAME and change this: ", dark: true, seen_in: "" },
    Part { at: "own.store/", key: "osfront", category: 0, came: "own.store/all.png", back: ("Your store is back", "system"), asks: "Change the first page of my OS Store. Start from NAME and change this: ", dark: false, seen_in: "osstore" },
    Part { at: "own.button/", key: "button", category: 0, came: "own.button/plain.png", back: ("Violet\u{2019}s button is plain again", "round"), asks: "Change the button you sit in on Home. Start from NAME and change this: ", dark: false, seen_in: "" },
    Part { at: "own.words/", key: "words", category: 0, came: "own.words/plain.png", back: ("Words are plain again", "letters"), asks: "Change the words over my keyboard. Start from NAME and change this: ", dark: false, seen_in: "faceplate-notes" },
    Part { at: "own.bar/", key: "storebar", category: 0, came: "own.bar/grey.png", back: ("The App Store\u{2019}s bar is back", "look"), asks: "Change the bar at the foot of my App Store. Start from NAME and change this: ", dark: false, seen_in: "store" },
];
/// Those the look of this phone has a setting for.
fn parts() -> impl Iterator<Item = &'static Part> {
    PARTS.iter().filter(|p| worn::parts().any(|w| w.0 == p.key))
}
const ICONS: usize = 0;
/// Her button (it is there with each of its looks but the plain one: look.rs `violet_stands`), and whether she stands there without one.
const BUTTON: &str = "button";
fn at_thumb(form: Form) -> bool {
    (form.key, form.value) == ("violet", "thumb")
}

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
/// Ten more ways, that evening (version 27): five buttons in her light, three keyboards, two bars of the App Store; no two alike beside each other.
const EVENING: i64 = 1_798_480_800;
/// And that night (version 28): four things her button can be. (Soft light, a sixth way for its light, was here for an evening: "that looks weird", the owner.)
const NIGHT: i64 = 1_798_491_600;
const ALL: [One; 40] = [
    One { part: 16, id: "drop", name: "A drop", line: "Black on the glass\u{2019}s edge", text: "Violet\u{2019}s button is a drop of black that stands on the lower edge of the glass, and her ring lights it. Touch it: it swells, lets go of the edge and opens. As it closes it flows back. It stands at the foot of Home.", sign: "round", made: NIGHT + 3, cut: [0.0, 0.5] },
    One { part: 16, id: "bare", name: "Only Violet", line: "Her ring, and no button", text: "There is no button any more, only Violet\u{2019}s ring on your page, black by day and white in the dark. Touch her, and the black fills her ring and opens. She stands at the foot of Home.", sign: "round", made: NIGHT + 2, cut: [0.0, 0.5] },
    One { part: 16, id: "tile", name: "A small tile", line: "As flat as your other tiles", text: "Violet sits in a small tile, in the tone of your other tiles and with a gap round it as between them. Touch it, and it turns black and opens. It stands at the foot of Home.", sign: "round", made: NIGHT + 1, cut: [0.0, 0.5] },
    One { part: 16, id: "hole", name: "A hole", line: "Violet, deep in your page", text: "The page is cut open: you see how thick it is, and Violet deep down in it. Touch her and she comes up. It is at the foot of Home.", sign: "round", made: NIGHT + 0, cut: [0.0, 0.5] },
    One { part: 6, id: "black", name: "Black keys", line: "White letters on black", text: "The keys of the keyboard are black and their letters white, by day and at night. Touch the text of a note to see them.", sign: "keyboard", made: EVENING + 7, cut: MIDDLE },
    One { part: 16, id: "turn", name: "Once round", line: "A light runs round the edge", text: "A light runs along the edge of Violet\u{2019}s button, once round in five seconds, and gets less behind it. Touch the button and all of the edge is lit. It stands at the foot of Home.", sign: "round", made: EVENING + 6, cut: [0.0, 0.5] },
    One { part: 16, id: "brim", name: "Black inside", line: "Light outside Violet\u{2019}s ring", text: "Violet\u{2019}s ring is where the light begins: inside it the button is black, outside it is lit, up to its edge. It stands at the foot of Home.", sign: "round", made: EVENING + 5, cut: [0.0, 0.5] },
    One { part: 18, id: "ink", name: "Black bar", line: "The App Store bar, black", text: "The bar at the foot of the App Store is as black as a key, with the kind you are in on white. In the dark it is white.", sign: "look", made: EVENING + 4, cut: MIDDLE },
    One { part: 6, id: "open", name: "Open letters", line: "Letters without boxes", text: "The letters of the keyboard stand on plain grey with no box round them. Only the space bar and the keys beside it have one. Touch the text of a note to see them.", sign: "keyboard", made: EVENING + 3, cut: MIDDLE },
    One { part: 16, id: "across", name: "Far side", line: "Light lands across from her", text: "Violet\u{2019}s light goes through the button, lands on the edge across from it, and goes round there as she turns. It stands at the foot of Home.", sign: "round", made: EVENING + 2, cut: [0.0, 0.5] },
    One { part: 18, id: "bare", name: "No bar", line: "Words at its foot, no bar", text: "At the foot of the App Store the words stand on the page itself, and only the kind you are in lies in black. A finger takes that along from word to word.", sign: "look", made: EVENING + 1, cut: MIDDLE },
    One { part: 16, id: "day", name: "Grey by day", line: "A light grey button", text: "On light pages Violet\u{2019}s button is grey, her ring is black, and her light on it is white. On dark pages it is dark, and she is white. It stands at the foot of Home.", sign: "round", made: EVENING, cut: [0.0, 0.5] },
    One { part: 1, id: "wave", name: "Wave", line: "Control center, a wide wave", text: "The control center from side to side, and its lower edge one wide wave that runs out level at both sides. All that stands in it is as you know it.", sign: "pill", made: LIKED + 17, cut: MIDDLE },
    One { part: 7, id: "ivory", name: "Ivory", line: "Warm, light pages", text: "Pages in ivory and boxes a shade lighter, on Home and in every app. In the dark everything stays black, and in the morning it is ivory again.", sign: "look", made: LIKED + 16, cut: MIDDLE },
    One { part: 12, id: "flower", name: "Flower", line: "A hand-drawn flower grows", text: "While Violet makes an app for you a seed goes to work, drawn by hand: it peeps out, looks round, jumps up, stretches its leaves and holds its breath. When your app is done it bursts into bloom. You see it on Home, at the top and on her page.", sign: "sprout", made: LIKED + 15, cut: [0.0, 0.5] },
    One { part: 12, id: "blossom", name: "Blossom", line: "A hand-drawn bud opens", text: "While Violet makes an app for you a bud opens, drawn by hand, and turns its face to you. In full bloom your app is done. You see it on Home, at the top and on her page.", sign: "sprout", made: LIKED + 14, cut: [0.0, 0.5] },
    One { part: 12, id: "dots", name: "Dots", line: "Dots draw your new app", text: "While Violet makes an app for you the dots leave her ring one by one and set down as the outline of the app. How far that is closed is how far she is.", sign: "dots", made: LIKED + 13, cut: [0.0, 0.5] },
    One { part: 14, id: "column", name: "At the left", line: "Words that stand still", text: "While you talk to Violet every line begins at the left and stays where it is. Up to nine lines are there at once, and the first ones go up.", sign: "letters", made: LIKED + 12, cut: [0.0, 0.5] },
    One { part: 10, id: "focus", name: "Out of focus", line: "The page behind blurs", text: "Pull down the control center, and the page behind it goes out of focus under a grey veil, as far as you pull. When Violet begins to listen, or looks at a page, that is out of focus for a moment.", sign: "motion", made: LIKED + 11, cut: MIDDLE },
    One { part: 11, id: "ring", name: "Ring first", line: "Violet\u{2019}s ring, then her word", text: "At the top Violet\u{2019}s ring stands before the camera and her word behind it: Listening, Thinking, Building.", sign: "round", made: LIKED + 10, cut: [0.0, 0.5] },
    One { part: 13, id: "letter", name: "Plain lens", line: "Large letters, no glass", text: "Move an end of marked text, and the words under your finger stand over it, large, on plain grey and not under glass. Touch a word twice, then pull a black dot.", sign: "lens", made: LIKED + 9, cut: [0.0, 0.5] },
    One { part: 16, id: "lit", name: "Her own light", line: "Violet lights her button", text: "Violet\u{2019}s ring lights the black button it sits in, and the light goes round with it. It stands at the foot of Home. Touch the button and it gets brighter.", sign: "round", made: LIKED + 8, cut: [0.0, 0.5] },
    One { part: 8, id: "firm", name: "Firm sliders", line: "Sliders that do not swing", text: "Volume, brightness and every other slider go where you leave them and stand there. At their ends they stop, and nothing gives.", sign: "pill", made: LIKED + 2, cut: MIDDLE },
    One { part: 9, id: "both", name: "Small bolt", line: "Number stays while charging", text: "The battery keeps its number while it charges, with a small bolt beside it.", sign: "look", made: LIKED + 1, cut: [0.0, 0.5] },
    One { part: 9, id: "plain", name: "Plain battery", line: "No number in it", text: "The battery at the top without its number. How full it is you still see, and while it charges the bolt is there as ever.", sign: "look", made: LIKED, cut: [0.0, 0.5] },
    One { part: 15, id: "wall", name: "Wall", line: "The OS Store, three across", text: "The first page of the OS Store has three phones beside each other and only their names under them, so you see twice as many at once.", sign: "system", made: LIKED - 1, cut: MIDDLE },
    One { part: 15, id: "parts", name: "By part", line: "The OS Store in groups", text: "The first page of the OS Store begins with your phone as it is now. Under it stands what you can change, part by part: the control center, the icons, Violet, the keyboard.", sign: "system", made: LIKED - 2, cut: MIDDLE },
    One { part: 17, id: "liquid", name: "Liquid words", line: "See what a space will write", text: "As you type, your page comes down round the word a space will write, in its own color, into the edge of the keyboard. Slide along the words and it follows your finger. Press space, and the word goes up into your text.", sign: "letters", made: LIKED - 3, cut: [0.0, 0.5] },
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
const PICTURES: [(&str, &[u8]); 54] = [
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
    ("own.keys/open.png", include_bytes!("ships/openkeys.png")),
    ("own.keys/black.png", include_bytes!("ships/blackkeys.png")),
    ("own.pages/ivory.png", include_bytes!("ships/ivory.png")),
    ("own.sliders/weight.png", include_bytes!("ships/weight.png")),
    ("own.sliders/firm.png", include_bytes!("ships/firm.png")),
    ("own.battery/plain.png", include_bytes!("ships/plain.png")),
    ("own.battery/both.png", include_bytes!("ships/both.png")),
    ("own.behind/focus.png", include_bytes!("ships/focus.png")),
    ("own.word/ring.png", include_bytes!("ships/ringfirst.png")),
    ("own.work/ring.png", include_bytes!("ships/ring.png")),
    ("own.work/flower.png", include_bytes!("ships/flower.png")),
    ("own.work/blossom.png", include_bytes!("ships/blossom.png")),
    ("own.work/dots.png", include_bytes!("ships/dots.png")),
    ("own.lens/glass.png", include_bytes!("ships/glass.png")),
    ("own.lens/letter.png", include_bytes!("ships/letter.png")),
    ("own.talk/column.png", include_bytes!("ships/left.png")),
    ("own.talk/middle.png", include_bytes!("ships/middle.png")),
    ("own.bar/grey.png", include_bytes!("ships/bargrey.png")),
    ("own.bar/ink.png", include_bytes!("ships/barink.png")),
    ("own.bar/bare.png", include_bytes!("ships/barbare.png")),
    ("own.store/all.png", include_bytes!("ships/storeall.png")),
    ("own.store/wall.png", include_bytes!("ships/storewall.png")),
    ("own.store/parts.png", include_bytes!("ships/storeparts.png")),
    ("own.button/plain.png", include_bytes!("ships/plainbutton.png")),
    ("own.button/lit.png", include_bytes!("ships/litbutton.png")),
    ("own.button/drop.png", include_bytes!("ships/dropbutton.png")),
    ("own.button/bare.png", include_bytes!("ships/barebutton.png")),
    ("own.button/tile.png", include_bytes!("ships/tilebutton.png")),
    ("own.button/hole.png", include_bytes!("ships/holebutton.png")),
    ("own.button/brim.png", include_bytes!("ships/brimbutton.png")),
    ("own.button/across.png", include_bytes!("ships/acrossbutton.png")),
    ("own.button/turn.png", include_bytes!("ships/turnbutton.png")),
    ("own.button/day.png", include_bytes!("ships/daybutton.png")),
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
/// What the store had once and the phone has no more: what grew while Violet made something. (27 December, the owner, of the plant: "not needed"; 28 December, of the text menu as a liquid: "not a fan of". Whoever has that on gets the phone's own back: faceplate/look.rs `WITHDRAWN`. And clear pages: nothing is out of focus where a page ends any more, on any phone, so it was no other form. And what a page did as Violet looked at it: it got a shade darker for whoever wanted that, and does so on every phone now.)
pub fn gone(repo: &str) -> bool {
    repo.starts_with("own.makes/") || repo.starts_with("own.sees/") || matches!(repo, "own.text/liquid" | "own.edges/clear")
}
/// What puts the one at this address on.
pub fn form(repo: &str) -> Option<Form> {
    match repo.strip_prefix(CONTROLS) {
        Some(what) => Form::of(worn::CONTROLS, what),
        None => at(repo).map(One::form),
    }
}
/// Those that are on this phone and not in use, by their address: a keyboard that was got, while another one is typed on. (Of nothing else more than one form is on the phone.)
pub fn rest() -> Vec<String> {
    all().filter(|o| boards::rests(PARTS[o.part].key, o.id)).map(|o| o.at().repo).collect()
}
/// One of those is taken off this phone. Nothing one sees is another for it.
pub fn loses(repo: &str) {
    if let Some(form) = form(repo) {
        boards::lost(form.key, form.value);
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
    let now = on(tried).find(|f| f.key == part.key).and_then(of_form);
    // (nobody has a plain button who has not got her at the thumb: there is none, and it is Home as it looks now)
    if part.key == BUTTON && now.is_none_or(One::came) && !on(tried).any(at_thumb) {
        return None;
    }
    let now = now.map(|o| format!("{}.png", o.at().repo));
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
        // (her button goes with its look, where she was not there before)
        None if form.key == BUTTON && !Form::on("violet").is_some_and(at_thumb) => Say::note("Violet\u{2019}s button is gone", "").sign("round"),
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
    // (the keyboard lists those that are on this phone, whichever is in use)
    if off { boards::lost(was.key, was.value) } else { boards::got(form.key, form.value) }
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
mod tests;
