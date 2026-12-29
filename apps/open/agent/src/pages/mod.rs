//! The agent's own pages in Studio (24 Dec, version 8 of the canvas: companion/mac/taste/os-store/v8/agent.js and .css, the
//! owner's choice): a black page, the ring, words. Everything begins with the phone and the Mac being one; after that one
//! talks or types, it says what it does, builds it while one watches, and asks before anything happens to the phone.
//!
//! - The ring stands over its words, never beside them; what it is doing is said at the phone's top edge (edge.rs), so no
//!   page says it again.
//! - `talk` is the page of a conversation and of a build: what was said, what goes on, what came of it, and what one writes.
//! - `pair` is the way to the Mac and the page about it; `lists` the chats.
//! - A page is drawn from what the agent knows, whole, and notes where a finger finds things (`Target`) and what moves by
//!   itself (`Live`). While only that moves, the same page is drawn again inside those boxes alone: so a part is always
//!   exactly what the whole page would be there.
//!
//! Lengths are points (360 × 800).
use super::*;
use std::time::Duration;
use violet::Rect;

mod act;
mod bar;
mod compose;
mod grows;
mod hard;
mod hold;
mod items;
mod lines;
mod lists;
mod menus;
mod pair;
mod pen;
mod poured;
mod pull;
mod ready;
mod select;
mod show;
mod slip;
mod steps;
/// The steps of the plan `job` was asked for with, as they stand (edge.rs), if the Mac says so.
pub(crate) fn plan_steps(a: &Agent, job: &crate::builds::Job) -> Option<Vec<(String, violet::top::Step)>> {
    use violet::top::Step as S;
    let plan = a.chat.plan.as_ref().filter(|p| p.id == job.id)?;
    let steps = steps::of_plan(plan, job.done?);
    (steps.len() > 1).then(|| steps.into_iter().map(|(words, is)| (words, match is { steps::Stands::Done => S::Done, steps::Stands::Now => S::Now, steps::Stands::Next => S::Next })).collect())
}
#[cfg(any(test, target_os = "macos"))]
pub mod scenes;
mod talk;
mod way;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod feel;
#[cfg(test)]
mod measures;
#[cfg(test)]
mod shifts;
#[cfg(test)]
mod stops;
#[cfg(test)]
mod talking;
#[cfg(test)]
mod walk;
#[cfg(test)]
mod ways;

pub use pair::kept;
pub use pen::{Live, Roll, Target};
use pen::*;

/// Where one has gone. Without a Mac there are only the pages that pair one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    /// The conversation: the first page of all.
    Talk,
    /// Which app is to be changed, and then what should change; or what a new one should do (wish.rs).
    Apps,
    Wish,
    Chats,
    /// An app the Mac builds or built, by its number.
    Build(u64),
    /// Something the Mac made and offers.
    Offer,
    Mac,
    Who,
    /// How a finished build looks, before and after, by its number; and something the Mac offers.
    Look(u64),
    LookOffer,
    /// The camera takes a picture for a question.
    Photo,
    /// The camera reads the Mac's code.
    Scan,
    /// The phone shows its own.
    Show,
}

/// A page as it can be seen: two of them never look the same.
#[derive(Clone, PartialEq, Debug)]
pub enum Scene {
    First,
    Scan,
    Show,
    /// The two are becoming one, or are one since a moment.
    Joining,
    Paired,
    Talk,
    /// A chat from before, by its id.
    Old(String),
    Apps,
    Wish,
    Chats,
    Build(u64),
    Offer,
    Look(u64),
    LookOffer,
    Photo,
    Mac,
    Who,
}

/// What stands over a page and floats.
#[derive(Clone, PartialEq, Debug)]
pub enum Float {
    /// What it did, step by step.
    Steps(Did),
    Unpair,
    /// Somebody else is to answer.
    Use(crate::models::Choice),
}

/// Whose steps they are.
#[derive(Clone, PartialEq, Debug)]
pub enum Did {
    /// What goes on in the conversation now.
    Now,
    Build(u64),
    Offer,
    /// What was done for an answer, by its words.
    For(String),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Menu {
    #[default]
    None,
    Plus,
    /// Who answers.
    Models,
}

/// Everything a finger can touch.
#[derive(Clone, PartialEq, Debug)]
pub enum Hit {
    // the head
    Chats,
    Mac,
    Back,
    New,
    // the conversation
    Orb,
    Tip(usize),
    Again,
    Copy(String),
    Say(String),
    // a plan
    BuildIt,
    Differently,
    Steps(Did),
    /// The line of a build in the talk: it opens to its steps, and closes.
    Works(u64),
    // what one writes
    Field,
    Plus,
    Mic,
    Go,
    /// Dictating: take back what was said.
    Drop,
    /// It is to be told at once, or after what goes on.
    When(bool),
    NoPicture,
    Photo,
    Screen,
    Shoot,
    // the plus key's menu
    Change,
    Begin,
    // what is wished for
    /// The app that is to be changed, by what it is opened by.
    App(String),
    /// It is taken out of the field again.
    Untag,
    /// The models come out of the field's key; how hard the one that answers thinks is the slider under its name there (hard.rs).
    Pick,
    Level,
    /// Beside a menu or a pop-up.
    Beside,
    /// On a pop-up, where nothing is.
    Nothing,
    /// The keyboard: a touch there is its own from the landing to the lift.
    Keys,
    /// This scrolls (`Pen::rolls`): no key, only looked for by what follows a finger.
    Rolls(Roll),
    // talking
    Mute,
    /// What she says, writes, thinks about and does ends; the talk goes on.
    Stop,
    End,
    // the foot
    Install,
    TryIt,
    NotNow,
    Retry,
    Leave,
    Open(String),
    Different,
    Restart,
    Settings,
    /// Put a finished build on the phone; look at it first; to its store; change it.
    Allow(u64),
    Discard(u64),
    See(u64),
    SeeOffer,
    ChangeOffer,
    ToStore(u64),
    ChangeIt(u64),
    /// The picture that pours, and one of its two words.
    Pour,
    Side(bool),
    // the lists
    /// The cross in the search.
    Clear,
    Chat(String),
    Build(u64),
    Offer,
    Search,
    // the Mac
    Read,
    Show,
    /// This phone is not online: where it joins a network.
    Wifi,
    Local,
    Cancel,
    Start,
    Awake(bool),
    Ask(bool),
    Who,
    Choose(crate::models::Choice),
    Unpair,
    Yes,
    No,
}

impl Hit {
    /// A small round key: its rim flows to the finger (478 of the canvas).
    fn is_alive(&self) -> bool {
        matches!(self, Hit::Back | Hit::Chats | Hit::New | Hit::Mac | Hit::Plus | Hit::Drop | Hit::Mic | Hit::Clear | Hit::Copy(_) | Hit::Say(_) | Hit::Again)
    }
}

/// What came of something the owner waited for: the foot asks what to do with it until they said.
#[derive(Clone, PartialEq, Debug)]
pub enum Outcome {
    /// A build of the Mac's ended, by its number.
    Build(u64),
    /// An app is on the phone: its name and title.
    App(String, String),
}

/// A finger on a page, from where it lands to where it lifts. What it can do is what the page had there as it was drawn, and
/// nothing else: a list that is not on the page cannot take a touch, and a key that is there cannot lose it.
#[derive(Clone, Debug)]
struct Finger {
    from: (f32, f32),
    last: (f32, f32),
    /// What it landed on: done when the finger lifts there. None beside everything.
    on: Option<Target>,
    /// What scrolls under it, and whether it does by now (one that ran on was caught by the touch, which then is no tap).
    rolls: Option<Roll>,
    rolling: bool,
    /// It landed on the keyboard, which has it down to its lift.
    keys: bool,
    /// It left what it landed on.
    off: bool,
    /// As it came down the signs of an answer were out: that touch only sent them away.
    signs: bool,
}
/// Since when something waits for a word from the Mac. Worked out on every pass from what the agent knows (`watch`), so nothing
/// can be forgotten in it.
#[derive(Default)]
pub struct Waits {
    say: Option<Instant>,
    plan: Option<Instant>,
    /// A message is on its way and the Mac has not taken it.
    unsent: Option<Instant>,
    /// This phone read a Mac's code and waits for that Mac.
    pairs: Option<Instant>,
}
impl Waits {
    /// How long `on` has been so by now.
    fn long(slot: &mut Option<Instant>, on: bool, now: Instant) -> Duration {
        if !on {
            *slot = None;
            return Duration::ZERO;
        }
        now.saturating_duration_since(*slot.get_or_insert(now))
    }
    /// The Mac whose code was read does not answer.
    pub fn no_mac(&self, now: Instant) -> bool {
        self.pairs.is_some_and(|at| now.saturating_duration_since(at) >= STUCK)
    }
    /// The message does not get through.
    pub fn stuck(&self, now: Instant) -> bool {
        self.unsent.is_some_and(|at| now.saturating_duration_since(at) >= STUCK)
    }
}
/// A Mac that is there answers within a moment; after this long it does not.
const ANSWERS: Duration = Duration::from_secs(8);
const STUCK: Duration = Duration::from_secs(20);

/// What moves by itself for a while, a bit each (`View::stir`): keys under a finger or just let go of, words that come on the
/// talking page, and the signs in the two keys at its foot.
const TOUCH: u32 = 1;
const WORDS: u32 = 2;
const FOOT: u32 = 4;
/// An answer that comes in the chat.
const COMING: u32 = 8;
/// The field: what is dictated, its caret, the signs in its keys, the name of who answers.
const FIELDS: u32 = 16;
/// The dots of the talking page's foot, while there is a voice or a thought in them.
const DOTS: u32 = 32;
/// Something of what is being made is on its way; and what she does now is said in other words.
const GROWS: u32 = 64;
const SAYS: u32 = 128;
/// The words under a picture, and this phone's own code.
const PAIRS: u32 = 256;
/// The slider of how hard she thinks.
const HARD: u32 = 512;
/// From this bit on: in which lines the words on the talking page move, or how many that answer has.
const LINES: u32 = 24;

/// The bit of `slid` that says the field was drawn.
const FIELD: u32 = 1 << 31;
/// The same for the ring.
const RING: u32 = 1 << 30;

/// Two taps on a word take it (violet::select): the first of them shows no signs yet.
const SIGNS_WAIT: Duration = Duration::from_millis(280);

/// So long the stroke takes through the microphone.
const STROKE: f32 = 0.22;

/// How far beside a key a finger may lift and still have pressed it, if nothing else is there.
const ROOM: f32 = 24.;

/// The ring over everything: one, wherever it stands, so it is the same dust that moves from the words to the middle.
struct Glow {
    ring: fp::ring::Ring,
    at: Instant,
    shown: bool,
    /// How far over its box its dust flies: while it works or listens, and until that has ebbed away.
    wide: (f32, Instant),
    /// Where it was drawn last (its middle and its size, on the screen) and in which of its places, and from where it flies
    /// since when.
    was: Option<(Spot, Place)>,
    flies: Option<(Place, Instant)>,
    /// Among the words it does not fly: it goes out where it was, since when, and comes in where something new is.
    out: Option<(Place, Instant)>,
}
type Place = (f32, f32, f32);
/// The places of the ring. From one to another it flies; in one it stands, or goes with what it stands in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Spot {
    /// In the middle of the first page.
    First,
    /// Over what Violet said last.
    Line,
    /// On the page one talks on, where a talk stands behind it: there it comes, and there it goes.
    Talk,
    /// Round what is being made.
    Work,
}
/// So long it goes out and comes in.
const GOES: f32 = 0.45;
/// So long it flies.
const FLIES: f32 = 0.5;

/// A page of hers is opened from elsewhere: from the next picture on, or since then.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Opens {
    No,
    Soon(Brings),
    Since(Instant, Brings),
}
/// What comes by itself on it, where it will stand (464 of the canvas, the owner: "I rather have the larger agent ring appear smoothly, instead of moving").
#[derive(Clone, Copy, PartialEq, Debug)]
enum Brings {
    /// The page one talks on, out of the phone's top edge, which shows nothing but black by then: her ring, and then the rest.
    All,
    /// Any other: it comes as one picture in a window of its own, with its keyboard and what is in the field, and her ring gets its light when that is all but whole. (27 December, of a
    /// key in Settings: "the agent ring moves weirdly, travels weirdly".)
    Ring,
}
/// So long after the first picture of such a page her ring begins, and so long it takes: the window is whole after 0.38 s (runtime/open/app_motion.rs).
const RING_AFTER: f32 = 0.26;
const RING_COMES: f32 = 0.35;
/// The ring comes in this long, from so much of its size and so far out of focus (points); what is said and the bar begin a little later.
const OPENS: f32 = 0.45;
const OPENS_FROM: f32 = 0.92;
const OPENS_SOFT: f32 = 3.;
const OPENS_REST: (f32, f32) = (0.24, 0.30);
impl Opens {
    /// How far the ring has come, and the rest of the page. None: all of it is there.
    fn far(self, now: Instant) -> Option<(f32, f32)> {
        let (at, brings) = match self {
            Opens::No => return None,
            // (nobody sees it yet: it is black as what one comes from)
            Opens::Soon(brings) => return Some((0., f32::from(u8::from(brings == Brings::Ring)))),
            Opens::Since(at, brings) => (at, brings),
        };
        let t = now.saturating_duration_since(at).as_secs_f32();
        let soft = fp::words::soft;
        match brings {
            Brings::All => (t < OPENS_REST.0 + OPENS_REST.1).then(|| (soft(t / OPENS), soft((t - OPENS_REST.0) / OPENS_REST.1))),
            Brings::Ring => (t < RING_AFTER + RING_COMES).then(|| (soft((t - RING_AFTER) / RING_COMES), 1.)),
        }
    }
}

pub struct View {
    pub page: Page,
    /// Where Back leads, the last first.
    back: Vec<Page>,
    /// The chat from before that is open.
    pub old: Option<String>,
    pub menu: Menu,
    pub float: Option<Float>,
    /// What is looked for among the chats, and whether it is being typed.
    pub search: String,
    pub seeking: bool,
    /// What is written while something goes on: told at once, or after it.
    pub at_once: bool,
    pub outcome: Option<Outcome>,
    /// The phone was just paired: the page that says so stands until Start.
    pub paired_at: Option<Instant>,
    /// The apps that can be changed, as the page of them was opened; and what the words of the step are about.
    pub apps: Vec<crate::wish::App>,
    pub about: Option<crate::wish::About>,
    /// A picture that goes with the next message; whether the Mac takes pictures, and where the person came from.
    pub picture: Option<crate::look::Held>,
    pub pictures_go: bool,
    pub came_from: String,
    /// The talk that goes on was begun with the power key, over another app: it is read along in the chat, where one lands (26 December, the owner: "when you open the agent
    /// via the power button and slide to open it I would like to land instantly on the chat").
    pub reads: bool,
    /// What the Mac builds now was asked for in the chat before this one: here it is not shown.
    pub elsewhere: bool,
    /// The build that was just said yes to: its page opens as soon as it goes on, so one sees it grow.
    pub expects: Option<u64>,
    /// Builds that wait and were left for now.
    pub left: Vec<u64>,
    finger: Option<Finger>,
    /// The keys a finger is on, and those it has just left.
    touch: RefCell<fp::touch::Touch<Hit>>,
    /// The small round ones among them: those answer in a way of their own.
    alive: RefCell<fp::alive::Alive<Hit>>,
    /// What moves by itself now, and what did when the page was last drawn whole.
    stirs: Cell<u32>,
    stirred: Cell<u32>,
    pub waits: Waits,
    pour: Cell<show::Pour>,
    poured: Cell<bool>,
    pictures: RefCell<show::Pictures>,
    /// How many of the builds that wait have their picture, and when that was looked at.
    there: usize,
    looked: Option<Instant>,
    pictured: Cell<motion::Slide>,
    awakes: Cell<motion::Slide>,
    asks: Cell<motion::Slide>,
    search_keys: Keyboard,
    field: RefCell<compose::Fields>,
    /// What is taken of the texts on the page, and the finger that does it.
    hold: RefCell<hold::Hold>,
    // ---- how it moves
    voice: Cell<motion::Slide>,
    writing: Cell<motion::Slide>,
    /// The page behind what floats over it, out of focus: as long as something does.
    veil: Cell<motion::Slide>,
    menu_in: Cell<motion::Slide>,
    /// The list of who answers, on its way (poured.rs); `menu_in` is as far as that then.
    list_out: RefCell<poured::Poured>,
    float_in: Cell<motion::Slide>,
    float_was: RefCell<Option<Float>>,
    /// The menu that is seen.
    menu_was: Cell<Menu>,
    /// What was touched last that something came out of.
    touched: Cell<Option<menus::Out>>,
    /// The key itself: while something stands out of it, it is not there a second time.
    came_of: RefCell<Option<Hit>>,
    menu_at: Cell<Box4>,
    /// How large the menu of the plus is that is open or was last; and what stands in the list of who answers.
    menu_size: Cell<(f32, f32)>,
    listed: RefCell<Vec<crate::models::Line>>,
    named: RefCell<compose::Named>,
    /// The rows of that list that are open, with their sliders.
    hard: RefCell<hard::Rooms>,
    /// Since when the step is there that asks for something: what it asks about appears in the field a moment after it.
    tagged: Cell<Option<Instant>>,
    /// The first page asks its question.
    greets: Cell<motion::Slide>,
    /// How high the field is, and what is written in it as the lines it takes.
    tall: Cell<fp::spring::Glide>,
    written: RefCell<(String, std::rc::Rc<Vec<String>>)>,
    /// What is being made, as it is seen; what of that stands in the talk, and since when; whether all of it has come in since the last whole picture.
    grown: RefCell<Vec<grows::Grew>>,
    bloomed: Cell<Option<grows::Bloomed>>,
    opened: Cell<bool>,
    /// What was asked for while talking is really being made (work.rs `makes_from`), as of the last pass of the loop.
    makes: bool,
    /// What she does now, in a line of its own.
    doing: RefCell<grows::Doing>,
    /// The words under a picture, where a Mac is paired.
    caption: RefCell<pair::Caption>,
    small: Cell<motion::Slide>,
    when: Cell<motion::Slide>,
    seeks: Cell<motion::Slide>,
    joined: Cell<motion::Slide>,
    /// Since when one page goes and another one comes after it; and what stands on this page goes for something else, as if it were another one.
    turns: Cell<Option<Instant>>,
    clears: Cell<bool>,
    /// The page before, while it goes; the canvas for it stays, for the next one (and for what is worked out ahead: ready.rs).
    under: RefCell<Canvas>,
    leaves_page: Cell<bool>,
    /// Which of the two round keys of the head are there (a bit each), and which were on the page before; and how one looks with no sign in it.
    heads: Cell<u8>,
    heads_were: Cell<u8>,
    bare_head: std::cell::OnceCell<Canvas>,
    ahead: ready::Ahead,
    /// The conversation is empty: the first page; how far down the screen the old page goes softly (the field stays).
    bare: Cell<bool>,
    fades_to: Cell<f32>,
    /// The ring of the page before is the one of this page, where it is by now.
    stays: Cell<bool>,
    field_top: Cell<f32>,
    /// So much higher than in the field do its keys stand: its box is on the way to being the bar one talks with (bar.rs `foot`).
    keys_up: Cell<f32>,
    /// What that box stands on, on its own way there and back.
    foot_at: Cell<fp::spring::Glide>,
    /// One began to talk on the page of a step: the chat behind that is not seen on the way, and what the step was about goes with what else stood in the field.
    /// The chat was in the picture before this one.
    chat_there: Cell<bool>,
    past_chat: Cell<bool>,
    left_step: RefCell<Option<crate::wish::About>>,
    glow: RefCell<Glow>,
    /// The page one talks on opens out of the black: from the next picture on, or since then.
    opens: Cell<Opens>,
    /// A slide that has not stood on a page yet stands where it belongs, with no movement.
    settled: Cell<bool>,
    list: RefCell<fp::scroll::Scroller>,
    /// The answer that comes, word by word; the lines of the talk as they were seen last, and how many of the last ones are not
    /// all there yet; whether the talk is longer than the page; how far what one can do with an answer has come after it.
    coming: RefCell<Option<items::Coming>>,
    /// Why there is no answer, as it was read already.
    noticed: RefCell<Option<String>>,
    lines: RefCell<Vec<u64>>,
    unread: Cell<usize>,
    fills: Cell<bool>,
    after: Cell<motion::Slide>,
    /// Every box, word and sign of the last whole picture, in the order they were drawn: for the ruler (measures.rs).
    #[cfg(test)]
    ruler: RefCell<Vec<measures::Drawn>>,
    /// The hint in the field; and the one before it, which goes first, and since when.
    hint: RefCell<(String, Option<(String, Instant)>)>,
    /// What stood in the talk in the last whole picture; and how far something that is new in it has not lifted it yet (points).
    talked: RefCell<Vec<talk::Stood>>,
    lift: Cell<fp::spring::Motion>,
    /// The answer further up whose signs are out, by its words, and whether they are to be; how far they are. One that was touched has them as soon as that was no first of two taps.
    signs_of: RefCell<Option<String>>,
    signs_out: bool,
    signs_in: Cell<motion::Slide>,
    signs_due: Option<(String, Instant)>,
    /// The chats that are thrown away: the rows that are pushed under the edge of the glass, what that keeps, and what became of them in the last pictures (slip.rs).
    taken: RefCell<fp::taken::Taken>,
    became: RefCell<Vec<fp::taken::Did>>,
    /// The build in the talk, and how far its steps are open (steps.rs).
    works: RefCell<steps::Works>,
    /// One was on its way when the loop looked last.
    slipped: Cell<bool>,
    /// The talking page: what is said there, the sign in its white key, how far the stroke is through the microphone, and the dots
    /// between the two.
    speaks: RefCell<talk::Speaks>,
    white: Cell<lines::Turning>,
    mic_off: Cell<f32>,
    dots: Cell<bar::Dots>,
    yes: Cell<motion::Slide>,
    stepped: Cell<Option<Instant>>,
    came: Cell<Option<(u64, Instant)>>,
    /// Which thing on the page the ring stood over last; and the one it has just left for something new, whose words take its place.
    crowned: Cell<Option<(u64, bool)>>,
    leaves: Cell<Option<(u64, Instant)>>,
    /// Where the ring stood over its words (its top).
    stood: Cell<Option<f32>>,
    // ---- what the last whole frame showed
    /// Nothing was done since that would have it look different: what one touches is what one sees.
    fresh: Cell<bool>,
    /// The slides that were asked for and the lists that were drawn (a bit each): only these can move.
    slid: Cell<u32>,
    rolled: Cell<u8>,
    scene: RefCell<Option<Scene>>,
    targets: RefCell<Vec<Target>>,
    live: RefCell<Vec<Live>>,
    /// Between which heights nothing of what scrolls goes out of sight now (points).
    clear: Cell<(f32, f32)>,
    drawn: Cell<Option<Instant>>,
    rows: RefCell<items::Rows>,
    // ---- the swipe back
    /// The page that is drawn is the one a step leads back to: what was written in the step is not there.
    aside: Cell<bool>,
    /// It is the chat, though one talks: what lies under the page one talks on as that is swiped away.
    behind_talk: Cell<bool>,
    pull: Option<pull::Pull>,
    two: RefCell<Option<pull::Two>>,
    /// The page that comes or goes by itself (way.rs), and that the next picture is of a page that does.
    way: RefCell<Option<violet::shop::turn::Slide>>,
    leads: Cell<Option<bool>>,
    /// The words over the field, and since when: they go by themselves.
    noted: RefCell<Option<(String, Instant)>>,
    /// What was done, one after the other; where the last box that floats was drawn.
    #[cfg(test)]
    done: Vec<Hit>,
    #[cfg(test)]
    grew: Cell<Option<Box4>>,
}

/// The design is in use.
pub fn on() -> bool {
    fp::studio::on()
}

impl View {
    pub fn new() -> View {
        let slide = || Cell::new(motion::Slide::at(0.));
        View {
            page: Page::Talk,
            back: Vec::new(),
            old: None,
            menu: Menu::None,
            float: None,
            search: String::new(),
            seeking: false,
            at_once: true,
            outcome: None,
            paired_at: None,
            apps: Vec::new(),
            about: None,
            picture: None,
            pictures_go: false,
            came_from: String::new(),
            reads: false,
            elsewhere: false,
            expects: None,
            left: Vec::new(),
            finger: None,
            touch: RefCell::new(Default::default()),
            alive: RefCell::new(Default::default()),
            stirs: Cell::new(0),
            stirred: Cell::new(0),
            waits: Waits::default(),
            pour: Cell::new(show::Pour::new()),
            poured: Cell::new(false),
            pictures: RefCell::new(show::Pictures::default()),
            there: 0,
            looked: None,
            pictured: slide(),
            awakes: slide(),
            asks: slide(),
            search_keys: Keyboard::with_action("done").leading(),
            field: RefCell::new(Default::default()),
            hold: RefCell::new(Default::default()),
            voice: slide(),
            writing: slide(),
            veil: slide(),
            menu_in: slide(),
            list_out: RefCell::default(),
            float_in: slide(),
            float_was: RefCell::new(None),
            menu_was: Cell::new(Menu::None),
            touched: Cell::new(None),
            came_of: RefCell::new(None),
            menu_at: Cell::new((0., 0., 0., 0.)),
            menu_size: Cell::new((0., 0.)),
            listed: RefCell::new(Default::default()),
            named: RefCell::new(Default::default()),
            hard: RefCell::new(Default::default()),
            tagged: Cell::new(None),
            greets: Cell::new(motion::Slide::at(1.)),
            tall: Cell::new(fp::spring::Glide::at(0.).evenly(motion::EVENLY)),
            written: RefCell::new((String::new(), std::rc::Rc::new(vec![String::new()]))),
            grown: RefCell::new(Vec::new()),
            bloomed: Cell::new(None),
            opened: Cell::new(false),
            makes: false,
            doing: RefCell::new(Default::default()),
            caption: RefCell::new(Default::default()),
            small: slide(),
            when: slide(),
            seeks: slide(),
            joined: slide(),
            turns: Cell::new(None),
            clears: Cell::new(false),
            under: RefCell::new(Canvas::new(0, 0)),
            leaves_page: Cell::new(false),
            heads: Cell::new(0),
            heads_were: Cell::new(0),
            bare_head: std::cell::OnceCell::new(),
            ahead: Default::default(),
            bare: Cell::new(true),
            fades_to: Cell::new(800.),
            stays: Cell::new(false),
            field_top: Cell::new(800.),
            keys_up: Cell::new(0.),
            foot_at: Cell::new(fp::spring::Glide::at(pen::FLOOR).evenly(motion::EVENLY)),
            chat_there: Cell::new(false),
            past_chat: Cell::new(false),
            left_step: RefCell::new(None),
            glow: RefCell::new(Glow { ring: fp::ring::Ring::new(fp::ring::TALK_POINTS), at: Instant::now(), shown: false, wide: (0., Instant::now()), was: None, flies: None, out: None }),
            opens: Cell::new(Opens::No),
            settled: Cell::new(false),
            list: RefCell::new(fp::scroll::Scroller::new(1., 0.)),
            coming: RefCell::new(None),
            lines: RefCell::new(Vec::new()),
            unread: Cell::new(0),
            fills: Cell::new(false),
            after: Cell::new(motion::Slide::at(1.)),
            #[cfg(test)]
            ruler: RefCell::new(Vec::new()),
            hint: Default::default(),
            talked: RefCell::new(Vec::new()),
            lift: Cell::new(fp::spring::Motion::at(0.)),
            signs_of: RefCell::new(None),
            signs_out: false,
            signs_in: slide(),
            signs_due: None,
            taken: RefCell::new(fp::taken::Taken::on_black().stacks()),
            became: RefCell::new(Vec::new()),
            works: Default::default(),
            slipped: Cell::new(false),
            speaks: RefCell::new(talk::Speaks::default()),
            white: Cell::new(lines::Turning::of(bar::ENDS, bar::look(bar::ENDS))),
            mic_off: Cell::new(0.),
            dots: Cell::new(bar::Dots::default()),
            yes: slide(),
            stepped: Cell::new(None),
            came: Cell::new(None),
            leaves: Cell::new(None),
            crowned: Cell::new(None),
            noticed: RefCell::new(None),
            stood: Cell::new(None),
            fresh: Cell::new(false),
            slid: Cell::new(0),
            rolled: Cell::new(0),
            scene: RefCell::new(None),
            targets: RefCell::new(Vec::new()),
            live: RefCell::new(Vec::new()),
            clear: Cell::new((0., 800.)),
            drawn: Cell::new(None),
            rows: RefCell::new(items::Rows::default()),
            aside: Cell::new(false),
            behind_talk: Cell::new(false),
            pull: None,
            two: RefCell::new(None),
            way: RefCell::new(None),
            leads: Cell::new(None),
            noted: RefCell::new(None),
            #[cfg(test)]
            done: Vec::new(),
            #[cfg(test)]
            grew: Cell::new(None),
        }
    }
    /// What was dictated is taken back: this is what is written, and the field has the room it had for it.
    pub fn dictation_undone(&self, text: &str) {
        self.field.borrow_mut().undone(text);
    }
    /// A dictation ended, and this is what is written now.
    pub fn dictation_left(&self, text: &str) {
        self.field.borrow_mut().left(text);
    }
    /// Go to a page; Back leads here again.
    pub fn go(&mut self, page: Page) {
        if self.page != page {
            self.leads(!self.back.contains(&page));
            match self.back.iter().position(|p| *p == page) {
                // (a page one came from is gone back to: no page is twice on the way back)
                Some(at) => self.back.truncate(at),
                // the camera and the phone's own code are two ways to do one thing: one takes the other's place
                None if matches!((self.page, page), (Page::Scan, Page::Show) | (Page::Show, Page::Scan)) => self.leads.set(None),
                None => self.back.push(self.page),
            }
            self.page = page;
            // (a list begins at its top; one that is gone back to stands where it was left)
            if matches!(page, Page::Chats | Page::Who | Page::Apps) {
                self.list.borrow_mut().set(0.);
            }
        }
        self.close();
    }
    /// Back to the conversation, from wherever.
    pub fn home(&mut self) {
        self.page = Page::Talk;
        self.back.clear();
        self.old = None;
        self.about = None;
        self.close();
    }
    fn go_back(&mut self) {
        // (a chat from before is still open under what one went to from it)
        if self.page == Page::Talk {
            self.old = None;
        }
        self.page = self.back.pop().unwrap_or(Page::Talk);
        self.leads(false);
        self.about = None;
        self.close();
    }
    /// Nothing floats over the page any more.
    fn close(&mut self) {
        self.menu = Menu::None;
        self.float = None;
        self.seeking = false;
        self.hard.get_mut().drops(Instant::now());
    }
    pub fn over(&self) -> bool {
        self.menu != Menu::None || self.float.is_some()
    }

    /// Where a value is on its way to there (1) or not (0).
    fn slide(&self, cell: &Cell<motion::Slide>, there: bool, now: Instant) -> f32 {
        self.slide_at(cell, 1., there, now)
    }
    /// The same, `pace` times as fast as everything else.
    fn slide_at(&self, cell: &Cell<motion::Slide>, pace: f32, there: bool, now: Instant) -> f32 {
        if let Some(i) = self.slides().iter().position(|s| std::ptr::eq(*s, cell)) {
            self.slid.set(self.slid.get() | 1 << i);
        }
        let mut s = cell.get();
        if self.settled.get() { s.go_at(pace, there, now) } else { s.set(if there { 1. } else { 0. }) }
        let v = s.at_now(now);
        cell.set(s);
        v
    }

    fn slides(&self) -> [&Cell<motion::Slide>; 16] {
        [&self.signs_in, &self.greets, &self.after, &self.yes, &self.pictured, &self.awakes, &self.asks, &self.voice, &self.writing, &self.veil, &self.menu_in, &self.float_in, &self.small, &self.when, &self.seeks, &self.joined]
    }

    /// One frame further for what moves by itself for a while. It is drawn in its own boxes, and once more whole when something
    /// of it begins or ends.
    fn stir(&self, a: &Agent, f: &Typography, now: Instant) -> u32 {
        let mut on = 0;
        let dt = self.stepped.replace(Some(now)).map_or(0., |at| now.saturating_duration_since(at).as_secs_f32());
        // (a page one comes to stands as it is)
        let stands = !self.settled.get() || motion::reduced();
        if self.touch.borrow_mut().step(now) | self.alive.borrow_mut().step(now) {
            on |= TOUCH;
        }
        let mut speaks = self.speaks.borrow_mut();
        if speaks.step(a, f, now) {
            // (in other lines their box is another one)
            on |= WORDS | speaks.place() << LINES;
        }
        drop(speaks);
        if self.read(a, f, now, stands) {
            on |= COMING;
        }
        if let Some(it) = self.coming.borrow().as_ref() {
            on |= (it.line() as u32) << LINES;
        }
        let rows = compose::rows(self, f, &a.composer.whole());
        let listed = if menus::lists(self.menu_was.get()) { self.menu_in.get().value() } else { 0. };
        if self.hard.borrow_mut().step(a, f, now, stands, (menus::lists(self.menu), listed > 0.002)) {
            on |= HARD;
        }
        // (under the list that came out of it nobody sees the key: it has its new words and its width at once, and the list goes back into that)
        let under = listed > 0.02;
        let comes = self.menu == Menu::None && listed > 0.002 || self.float.is_none() && self.float_in.get().value() > 0.002;
        if self.field.borrow_mut().step(a, f, &rows, now, stands) | self.named.borrow_mut().step(a, f, now, stands, under, comes) {
            on |= FIELDS;
        }
        if self.grows(now) {
            on |= GROWS;
        }
        if self.doing.borrow().changes(now) {
            on |= SAYS;
        }
        if self.caption.borrow().moves(now) || *self.scene.borrow() == Some(Scene::Show) && a.composer.pair.shown.borrow().moves() {
            on |= PAIRS;
        }
        on |= self.talks(a, now, dt, stands);
        self.stirs.set(on);
        on
    }

    /// The foot of the talking page a frame further: what its two keys say, and the dots between them.
    fn talks(&self, a: &Agent, now: Instant, dt: f32, stands: bool) -> u32 {
        let (talks, sign) = (a.home_session, if a.home_session && a.answers() { bar::STOPS } else { bar::ENDS });
        let off = f32::from(u8::from(a.muted && talks));
        if stands || self.voice.get().value() < 0.01 {
            // (nobody sees it yet, or any more: it is as one will find it)
            self.white.set(lines::Turning::of(sign, bar::look(sign)));
            self.mic_off.set(off);
            self.dots.set(bar::Dots::default());
            return 0;
        }
        let mut on = 0;
        // (a talk that ends goes as it stood)
        if talks {
            let mut white = self.white.get();
            white.turn(sign, bar::look(sign), now);
            let turns = white.step(now) || white.stood(now) < bar::STANDS;
            self.white.set(white);
            let was = self.mic_off.get();
            self.mic_off.set(was + (off - was).clamp(-dt / STROKE, dt / STROKE));
            if turns || self.mic_off.get() != off {
                on |= FOOT;
            }
        }
        let mut dots = self.dots.get();
        if dots.step(talk::state(a), dt) {
            on |= DOTS;
        }
        self.dots.set(dots);
        on
    }

    /// Follow the talk: which lines are new, and the answer that comes, a frame further. True while something of it moves.
    fn read(&self, a: &Agent, f: &Typography, now: Instant, stands: bool) -> bool {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let lines: Vec<u64> = a.lines.iter().map(|l| {
            let mut h = DefaultHasher::new();
            l.hash(&mut h);
            h.finish()
        }).collect();
        let was = self.lines.replace(lines.clone());
        // (a talk keeps its last lines only: how many of them are new is how far the old ones have moved up)
        let new = (0..=lines.len()).find(|n| was.ends_with(&lines[..lines.len() - n])).unwrap_or(0);
        let here = *self.scene.borrow() == Some(Scene::Talk) && (!a.home_session || self.reads);
        let mut coming = self.coming.borrow_mut();
        let mut rows = self.rows.borrow_mut();
        let notice = talk::notice(a, now).map(|n| n.1.into_owned());
        let mut noticed = self.noticed.borrow_mut();
        if stands || !here || new > 3 {
            // what one comes to stands there; of an answer that is still being written what is known by now
            self.unread.set(0);
            *coming = a.partial.as_ref().filter(|_| (here || stands) && notice.is_none()).map(|text| items::Coming::new(rows.answer(f, text), true, f));
            *noticed = notice;
            return false;
        }
        if notice.is_none() {
            *noticed = None;
        }
        let mut unread = (self.unread.get() + new).min(lines.len());
        // your own words are there at once, and what stands before them, too
        if let Some(n) = a.lines[lines.len() - unread..].iter().rposition(|l| l.0) {
            unread -= n + 1;
            *coming = None;
        }
        loop {
            let line = a.lines.get(lines.len() - unread).filter(|_| unread > 0);
            let (text, whole) = match (line, &notice, &a.partial) {
                (Some((_, text)), ..) => (text, true),
                (None, Some(why), _) if *noticed != notice => (why, true),
                (None, None, Some(text)) => (text, false),
                _ => {
                    *coming = None;
                    break;
                }
            };
            // (an answer that ends goes on with its last words; why there is none begins anew)
            let why = line.is_none() && notice.is_some();
            if coming.as_ref().is_some_and(|c| c.why != why) {
                *coming = None;
            }
            let set = rows.answer(f, text);
            let it = coming.get_or_insert_with(|| items::Coming::new(set.clone(), false, f));
            it.why = why;
            let moves = it.step(f, set, whole, now);
            if !it.done() {
                self.unread.set(unread);
                return moves;
            }
            *coming = None;
            if why {
                noticed.clone_from(&notice);
            } else {
                unread -= 1;
            }
        }
        self.unread.set(unread);
        false
    }

    /// Something comes, goes or changes its place now.
    pub fn moving(&self) -> bool {
        self.slides().iter().any(|s| s.get().moving())
            || self.turns.get().is_some()
            || self.on_its_way()
            || self.list_moves()
            || self.tagged.get().is_some()
            || matches!(self.opens.get(), Opens::Soon(_) | Opens::Since(_, Brings::All))
            || grows::blooming(self)
            || self.works.borrow().moves()
            || self.tall.get().moving()
            || self.lift.get().moving()
            || self.taken.borrow().closing()
            || self.hint.borrow().1.as_ref().is_some_and(|w| self.drawn.get().is_none_or(|d| d.saturating_duration_since(w.1).as_secs_f32() < compose::HINTS))
            || self.field.borrow().grows()
            || self.glow.borrow().flies.is_some()
            || self.glow.borrow().out.is_some()
            // (a new line of an answer lifts what is above it, if the page is full)
            || self.fills.get() && self.coming.borrow().as_ref().is_some_and(|c| c.lifts())
            || self.list.borrow().moving()
            // (a row of the list opens, and one closes)
            || self.hard.borrow().moving()
            // (until a frame showed it in its place)
            || self.came.get().is_some_and(|(_, at)| self.drawn.get().is_none_or(|d| d.saturating_duration_since(at).as_secs_f32() < talk::COMES))
            || self.leaves.get().is_some_and(|(_, at)| self.drawn.get().is_none_or(|d| d.saturating_duration_since(at).as_secs_f32() < items::ROOM_GOES))
    }

    /// Where the finger finds something: the topmost, as the page was drawn.
    pub fn at(&self, x: f32, y: f32) -> Option<Hit> {
        self.under(x, y).map(|t| t.hit)
    }
    fn under(&self, x: f32, y: f32) -> Option<Target> {
        self.targets.borrow().iter().rev().find(|t| t.holds(x, y) && !matches!(t.hit, Hit::Rolls(_))).cloned()
    }
    /// What scrolls there. Everything in it was drawn before it was noted, so the first thing found is it, or lies over it.
    fn rolls(&self, x: f32, y: f32) -> Option<Roll> {
        match self.targets.borrow().iter().rev().find(|t| t.holds(x, y)) {
            Some(Target { hit: Hit::Rolls(which), .. }) => Some(*which),
            _ => None,
        }
    }
    /// It is still on the page.
    fn there(&self, hit: &Hit) -> bool {
        self.targets.borrow().iter().any(|t| t.hit == *hit)
    }

    /// A page begins to be drawn: nothing is there yet.
    fn begin(&self) {
        self.targets.borrow_mut().clear();
        #[cfg(test)]
        self.ruler.borrow_mut().clear();
        self.live.borrow_mut().clear();
        self.clear.set((0., 800.));
        self.slid.set(0);
        self.rolled.set(0);
        self.heads.set(0);
        self.opened.set(false);
        self.doing.borrow_mut().begin();
    }
    /// It is drawn. What was not on it does not move: a list that ran on unseen would take the next touch for the one that
    /// stops it, and a slide would have the page drawn for ever.
    fn end(&self, talk: &mut fp::scroll::Scroller) {
        self.fresh.set(true);
        self.doing.borrow_mut().end();
        for (i, slide) in self.slides().into_iter().enumerate() {
            if self.slid.get() & 1 << i == 0 && slide.get().moving() {
                let mut s = slide.get();
                s.finish();
                slide.set(s);
            }
        }
        if self.slid.get() & RING == 0 {
            let mut g = self.glow.borrow_mut();
            (g.was, g.flies, g.out) = (None, None, None);
        }
        if self.slid.get() & FIELD == 0 {
            let mut tall = self.tall.get();
            tall.set(tall.target);
            self.tall.set(tall);
            self.field.borrow_mut().stand();
            self.hard.borrow_mut().rest();
        }
        for (which, list) in [(Roll::Talk, talk), (Roll::List, &mut *self.list.borrow_mut())] {
            if self.rolled.get() & 1 << which as u8 == 0 && (list.moving() || list.tracking()) {
                list.set(list.offset().max(0.));
            }
        }
    }

    #[cfg(test)]
    pub fn target(&self, hit: &Hit) -> Option<(f32, f32, f32, f32)> {
        self.targets.borrow().iter().rev().find(|t| t.hit == *hit).map(|t| t.at)
    }
}

/// The page that is to be seen.
pub fn scene(a: &Agent) -> Scene {
    let v = &a.composer.view;
    if v.paired_at.is_some() && a.paired() && !a.rejoin {
        return Scene::Paired;
    }
    if a.joins() && a.invitation.is_some() {
        return Scene::Joining;
    }
    match v.page {
        Page::Scan => Scene::Scan,
        Page::Show => Scene::Show,
        _ if !a.paired() => Scene::First,
        Page::Chats => Scene::Chats,
        Page::Apps => Scene::Apps,
        Page::Wish if v.about.is_some() => Scene::Wish,
        Page::Mac => Scene::Mac,
        Page::Who => Scene::Who,
        Page::Build(id) if a.builds.job(id).is_some() => Scene::Build(id),
        Page::Look(id) if a.builds.job(id).is_some() => Scene::Look(id),
        Page::LookOffer if a.staged_offer.is_some() => Scene::LookOffer,
        Page::Photo => Scene::Photo,
        Page::Offer if a.staged_offer.is_some() => Scene::Offer,
        // (what one looked at is gone)
        _ => v.old.as_ref().filter(|id| a.chats.find(id).is_some()).map_or(Scene::Talk, |id| Scene::Old(id.clone())),
    }
}

fn page(p: &mut Pen, a: &Agent, scene: &Scene) {
    match scene {
        Scene::First => pair::first(p, a),
        Scene::Scan => pair::scan(p, a),
        Scene::Show => pair::show(p, a),
        Scene::Joining => pair::joining(p, a),
        Scene::Paired => pair::paired(p, a),
        Scene::Mac => pair::mac(p, a),
        Scene::Who => pair::who(p, a),
        Scene::Chats => lists::chats(p, a),
        Scene::Apps => select::apps(p, a),
        Scene::Look(id) => show::build(p, a, *id),
        Scene::LookOffer => show::offer(p, a),
        Scene::Photo => pair::photo(p, a),
        Scene::Talk | Scene::Wish | Scene::Old(_) | Scene::Build(_) | Scene::Offer => talk::page(p, a, scene),
    }
}

/// Nobody sees the page: whatever is on its way is where it goes, and one that has changed is simply there. The next frame shows
/// it so.
pub fn stand(a: &Agent) {
    let v = &a.composer.view;
    v.scene.replace(Some(scene(a)));
    v.settled.set(false);
    v.leaves_page.set(false);
    v.turns.set(None);
    v.arrives();
    v.leads.set(None);
    v.tagged.set(None);
    v.came.set(None);
    v.leaves.set(None);
    v.talked.borrow_mut().clear();
    v.hard.borrow_mut().rest();
    {
        let mut g = v.glow.borrow_mut();
        (g.was, g.flies, g.out) = (None, None, None);
    }
    v.list_ends();
    for slide in v.slides() {
        let mut s = slide.get();
        s.finish();
        slide.set(s);
    }
    let mut kb = a.composer.kb.get();
    kb.set(if a.composer.typing { 1. } else { 0. });
    a.composer.kb.set(kb);
    a.composer.kb_on.set(a.composer.typing);
}

/// What this page has in place of what else it shows: a talk in which nothing was said yet; no code, because this phone has no way to its Mac; no picture of the camera. Where that changes one
/// page follows the other, as if it were another one.
fn bare(a: &Agent, here: &Scene, now: Instant) -> bool {
    match here {
        Scene::Talk => talk::bare(a, now),
        Scene::Show => pair::kept(a).is_some(),
        Scene::Scan => a.camera_failed,
        _ => false,
    }
}

/// The whole screen at `now`.
pub fn draw(a: &Agent, cv: &mut Canvas, f: &Typography, now: Instant) {
    let v = &a.composer.view;
    let here = scene(a);
    v.pull_soon(a, f, now);
    let leads = v.leads.take();
    if v.pulled() {
        v.scene.replace(Some(here.clone()));
        pull::draw(a, cv, f, now);
        return v.drawn.set(Some(now));
    }
    // another page: the one that was here goes, and then this one comes
    let was = v.scene.replace(Some(here.clone()));
    let bare = bare(a, &here, now);
    let other = was.as_ref().is_some_and(|w| *w != here);
    // (while one talks nothing fades over: the ring, the words and the keys go their own ways there)
    let talks = a.home_session && !v.reads || v.voice.get().value() > 0.01;
    let clears = v.clears.take();
    let turned = !other && !(talks && here == Scene::Talk) && was.is_some() && (v.bare.get() != bare || clears && here == Scene::Talk) && v.settled.get();
    // (the step that asks for something is this page with another question: its field and its ring stay, and go where they belong there; also when one says it, and the field becomes
    // the bar one talks with)
    let asks = |s: &Scene| matches!(s, Scene::Talk | Scene::Wish);
    let steps = other && asks(&here) && was.as_ref().is_some_and(asks) && v.settled.get();
    // (what is opened comes from the right, and goes back there)
    let way = leads.filter(|comes| other && !steps && !talks && !motion::reduced() && was.as_ref().is_some_and(|was| way::is_over(was, &here, *comes)));
    if !other && v.goes_on(cv, now) {
        return v.drawn.set(Some(now));
    }
    if let Some(comes) = way {
        v.sets_off(cv, comes, now);
        let mut g = v.glow.borrow_mut();
        (g.was, g.flies, g.out) = (None, None, None);
    } else if other {
        v.arrives();
    }
    let stood = v.glow.borrow().was;
    v.bare.set(bare);
    if (other || turned) && !motion::reduced() {
        v.fades_to.set(if other && !steps || turned && here != Scene::Talk { 800. } else { v.field_top.get() });
        if way.is_none() {
            let mut last = v.under.borrow_mut();
            ready::fits(&mut last, cv);
            last.copy_rows(cv, 0, cv.h as i32);
        }
        v.leaves_page.set(way.is_none());
        v.heads_were.set(v.heads.get());
        v.turns.set(way.is_none().then_some(now));
        v.past_chat.set(steps && a.home_session && !v.reads);
        // (the lists of another page begin anew)
        if other {
            v.settled.set(steps);
            v.touch.borrow_mut().rest();
            v.alive.borrow_mut().rest();
        }
        // (another page has its keyboard up or down as it comes: the one that was there goes with its page)
        if other && !steps {
            a.composer.kb.set(motion::Slide::at(f32::from(u8::from(a.composer.typing))));
            a.composer.kb_on.set(a.composer.typing);
        }
    }
    if other || here != Scene::Wish {
        v.tagged.set((other && here == Scene::Wish && !motion::reduced()).then_some(now));
    }
    v.stirred.set(v.stir(a, f, now));
    v.slips(now);
    // (opened from elsewhere: from this picture on)
    if let (Opens::Soon(brings), true) = (v.opens.get(), a.focused) {
        v.opens.set(Opens::Since(now, brings));
    }
    if v.opens.get().far(now).is_none() {
        v.opens.set(Opens::No);
    }
    v.begin();
    v.hold.borrow_mut().begin(now);
    // (it goes down on a page that has none, too: else it would be on its way for as long as one is there)
    a.composer.keyboard_at(now);
    cv.reset_clip();
    cv.fill(cv.bounds(), BLACK);
    let mut p = Pen::new(cv, f, v, now, true);
    page(&mut p, a, &here);
    hold::over(&mut p);
    v.end(&mut a.composer.log.borrow_mut().scroll);
    v.settled.set(true);
    if way.is_some() {
        v.lies(cv);
        return v.drawn.set(Some(now));
    }
    // (the ring flies on from there, or goes on from there with what it stands in: the picture of the page before goes without it, and under it)
    if other || turned {
        let g = v.glow.borrow();
        let same = steps && stood.is_some_and(|s| g.was.is_some_and(|w| w.0 == s.0));
        v.stays.set(same);
        if let Some((x, y, side)) = g.flies.map(|f| f.0).or(stood.filter(|_| same).map(|s| s.1)).filter(|_| v.leaves_page.get()) {
            // (as far as its dust flies, and no further: the words are close under it)
            let r = side * (0.54 + g.wide.0);
            v.under.borrow_mut().fill(fp::bounds(x - r, y - r, 2. * r, 2. * r), BLACK);
        }
    }
    match v.turns.get().and_then(|at| turned_so_far(now.saturating_duration_since(at).as_secs_f32())) {
        None => {
            v.turns.set(None);
            v.leaves_page.set(false);
        }
        Some(seen) => {
            // (nothing of it lies over the field that stays)
            // (and where that has gone down since, the page that comes has more room than the one before: there it comes out of the black as everywhere. It stood there at once, and the question, which goes down with the field, was cut
            // in two: pale over the line where the field had been, and bright under it)
            let (had, has) = (v.fades_to.get(), v.field_top.get());
            let rows = if had < 800. { has } else { 800. };
            if had < has {
                v.under.borrow_mut().fill(fp::bounds(0., had, 360., has - had), BLACK);
            }
            let bare = v.bare_head.get_or_init(|| {
                let mut c = Canvas::new(HEAD as usize * 2, HEAD as usize * 2);
                c.fill(c.bounds(), BLACK);
                Pen::new(&mut c, f, v, now, false).blob((0., 0., HEAD, HEAD), HEAD / 2., KEY);
                c
            });
            let stands: Vec<(Rect, &Canvas)> = HEADS.iter().enumerate().filter(|(i, _)| v.heads.get() & v.heads_were.get() & 1 << i != 0).map(|(_, x)| (fp::bounds(*x, HEAD_TOP, HEAD, HEAD), bare)).collect();
            violet::shop::turn::through(cv, &v.under.borrow(), seen, fp::px(rows).clamp(0, 1600) as usize, &stands);
            // (the ring that both have is always there)
            if let Glow { ring, was: Some((_, (x, y, side))), flies, .. } = &*v.glow.borrow() {
                if flies.is_some() || v.stays.get() {
                    ring.draw_faint(cv, *x, *y, *side, WHITE, 1. - seen[1]);
                }
            }
        }
    }
    v.drawn.set(Some(now));
}

/// One page after the other (562 of the canvas): so long the one that was there goes into the black, and so long the one that is there now comes out of it (s).
const PAGE_GOES: f32 = 0.11;
const PAGE_COMES: f32 = 0.25;
/// How much is seen of the one and of the other, so long after the touch: never something of both. None: the new one stands. (The first picture after the touch already shows it.)
fn turned_so_far(since: f32) -> Option<[f32; 2]> {
    use fp::spring::bezier;
    let t = since + 1. / 60.;
    let goes = 1. - bezier([0.3, 0., 0.7, 1.], (t / PAGE_GOES).min(1.));
    let comes = bezier([0.3, 0.1, 0.3, 1.], ((t - PAGE_GOES) / PAGE_COMES).clamp(0., 1.));
    (t < PAGE_GOES + PAGE_COMES).then_some([goes, comes])
}

/// Something on the page is on its way.
pub fn moves(a: &Agent) -> bool {
    moves_all(a) || a.composer.view.taken.borrow().animating()
}
/// Something on the page changes its place, so all of it is drawn.
fn moves_all(a: &Agent) -> bool {
    a.composer.view.pull_goes_on() || a.composer.view.pours() || a.composer.view.moving() || a.composer.kb.get().moving() || a.composer.log.borrow().scroll.moving() || a.composer.view.hold.borrow().moves()
}

/// What the next frame has to draw when there is no news.
pub fn motion(a: &Agent, now: Instant) -> Motion {
    let v = &a.composer.view;
    if v.scene.borrow().as_ref() != Some(&scene(a)) || moves_all(a) {
        return Motion::Whole;
    }
    let Some(drawn) = v.drawn.get() else { return Motion::Whole };
    // (what the edge keeps of a chat is over)
    if v.taken.borrow().due().is_some_and(|at| now >= at) {
        return Motion::Whole;
    }
    if v.stirs.get() != 0 {
        return Motion::Parts;
    }
    let due = |l: &Live| now.saturating_duration_since(drawn) >= l.waits(drawn);
    if v.live.borrow().iter().any(due) { Motion::Parts } else { Motion::Still }
}

/// Only what moves by itself, over the last whole frame the canvas still holds: the page drawn inside those boxes alone.
pub fn parts(a: &Agent, cv: &mut Canvas, f: &Typography, now: Instant) -> Option<Vec<Rect>> {
    let v = &a.composer.view;
    let here = scene(a);
    v.slips(now);
    if v.scene.borrow().as_ref() != Some(&here) || moves_all(a) || v.stir(a, f, now) != v.stirred.get() {
        return None;
    }
    let boxes: Vec<Rect> = v.live.borrow().iter().map(|l| l.at).collect();
    for &r in &boxes {
        cv.set_clip(r);
        cv.fill(r, BLACK);
        let mut p = Pen::new(cv, f, v, now, false);
        page(&mut p, a, &here);
        hold::again(&mut p);
    }
    cv.reset_clip();
    v.drawn.set(Some(now));
    Some(boxes)
}

/// How far the ring has flown after `t` of its time.
fn flown(t: f32) -> f32 {
    motion::cubic_bezier(0.3, 0., 0.1, 1., t)
}

/// The ring `side` across with its left top at (x, y) of the place `spot`, in `mode`, hearing `level`.
fn ring(p: &mut Pen, spot: Spot, x: f32, y: f32, side: f32, mode: fp::ring::Mode, level: f32) {
    let mut g = p.view.glow.borrow_mut();
    // (one ring on all pages: from another place it flies here, wherever here is by then)
    let to: Place = (x + side / 2., y + p.down + side / 2., side);
    let mut at = to;
    let new = g.was.is_none();
    if p.view.pulled() || p.view.on_its_way() || motion::reduced() {
        (g.was, g.flies, g.out) = (None, None, None);
    } else {
        if let Some((left, was)) = g.was.filter(|w| w.0 != spot) {
            g.flies = (left != Spot::Talk && spot != Spot::Talk).then_some((was, p.now));
        }
        if let Some((from, since)) = g.flies {
            let t = p.now.saturating_duration_since(since).as_secs_f32() / FLIES;
            if t < 1. {
                let k = flown(t);
                at = (menus::between(from.0, to.0, k), menus::between(from.1, to.1, k), menus::between(from.2, to.2, k));
            } else {
                g.flies = None;
            }
        }
        g.was = Some((spot, at));
    }
    let (x, y, side) = (at.0 - at.2 / 2., at.1 - p.down - at.2 / 2., at.2);
    // (where there was none it comes softly)
    if new && g.out.is_none() && p.whole && p.view.settled.get() && !p.view.pulled() && !p.view.on_its_way() && !motion::reduced() {
        g.out = p.now.checked_sub(Duration::from_secs_f32(GOES * 0.35)).map(|at| ((0., 0., 0.), at));
    }
    if !g.shown {
        // (the same dust at the same time as the ring in the top edge, which grew into this one: apps/open/topedge/src/cloth.rs)
        g.ring = fp::ring::Ring::settled(fp::ring::TALK_POINTS, mode, if cfg!(test) { 0. } else { fp::ring::clock() });
        g.at = p.now;
        g.shown = true;
    }
    let dt = p.now.saturating_duration_since(g.at).as_secs_f32();
    g.at = p.now;
    // (while one sets how hard she thinks, she shows it)
    let mode = if mode == fp::ring::Mode::Idle && menus::lists(p.view.menu) && p.view.hard.borrow().how().is_some() { fp::ring::Mode::Think } else { mode };
    g.ring.set(mode);
    if let Some(hard) = p.view.thinks_hard() {
        g.ring.hard(hard);
    }
    if level > 0. {
        g.ring.push(level);
    }
    g.ring.step(dt);
    p.view.slid.set(p.view.slid.get() | RING);
    let mut comes = 1.;
    if let Some((from, since)) = g.out {
        let t = p.now.saturating_duration_since(since).as_secs_f32() / GOES;
        if from.2 > 0. {
            p.faded(1. - t / 0.4, |p| {
                let ink = p.ink(WHITE);
                g.ring.draw(p.cv, from.0, from.1, from.2, ink);
            });
        }
        comes = (t - 0.35) / 0.65;
        if t >= 1. {
            g.out = None;
        }
    }
    if let Some((k, _)) = p.view.opens.get().far(p.now) {
        // (it comes where it stands, a little smaller and out of focus)
        let (cx, cy, s) = (x + side / 2., y + p.down + side / 2., side * (OPENS_FROM + (1. - OPENS_FROM) * k));
        let room = fp::bounds(cx - s * 0.8, cy - s * 0.8, s * 1.6, s * 1.6);
        fp::focus::soft(p.cv, room, OPENS_SOFT * (1. - k), k * p.seen, WHITE, |own, dx, dy| g.ring.draw(own, cx + dx as f32 / fp::SCALE, cy + dy as f32 / fp::SCALE, s, WHITE));
    } else {
        p.faded(comes, |p| {
            let ink = p.ink(WHITE);
            g.ring.draw(p.cv, x + side / 2., y + p.down + side / 2., side, ink);
        });
    }
    let moves = g.ring.lively();
    let reach = match mode {
        fp::ring::Mode::Listen => 0.18,
        fp::ring::Mode::Build => 0.12,
        // (they fall a few points)
        fp::ring::Mode::Stopped => 0.08,
        _ => 0.02,
    };
    if reach >= g.wide.0 || p.now.saturating_duration_since(g.wide.1).as_secs_f32() > 1.2 {
        g.wide = (reach, p.now);
    }
    // (out of focus it is larger)
    let more = side * g.wide.0 + if p.view.opens.get() == Opens::No { 0. } else { 3. * OPENS_SOFT };
    drop(g);
    if moves {
        p.lives(x - more, y - more, side + 2. * more, side + 2. * more, 0);
    }
}

/// The ring goes out where it was: what stands in the talk now is no word of hers.
fn ring_goes(p: &mut Pen) {
    let mut g = p.view.glow.borrow_mut();
    // (it stood there in the picture before this one and stands nowhere in this one: it goes from there, once)
    if g.out.is_none() && p.view.slid.get() & RING == 0 && p.whole && p.view.settled.get() && !motion::reduced() {
        g.out = g.was.take().map(|w| (w.1, p.now));
    }
    let Some((from, since)) = g.out else { return };
    let t = p.now.saturating_duration_since(since).as_secs_f32() / GOES;
    if t >= 0.4 || p.view.pulled() || p.view.on_its_way() {
        g.out = None;
        return;
    }
    let dt = p.now.saturating_duration_since(g.at).as_secs_f32();
    g.at = p.now;
    g.ring.step(dt);
    p.view.slid.set(p.view.slid.get() | RING);
    p.faded(1. - t / 0.4, |p| {
        let ink = p.ink(WHITE);
        g.ring.draw(p.cv, from.0, from.1, from.2, ink);
    });
}

/// A small ring that turns: something is on its way.
fn turning(p: &mut Pen, x: f32, y: f32, side: f32, c: u32) {
    let ink = p.ink(c);
    if motion::reduced() {
        fp::ring::Ring::settled(fp::ring::POINTS, fp::ring::Mode::Load, 0.).draw(p.cv, x + side / 2., y + p.down + side / 2., side, ink);
        return;
    }
    fp::ring::draw(p.cv, x + side / 2., y + p.down + side / 2., side, fp::ring::Mode::Load, seconds(p.now), ink);
    p.lives(x, y, side, side, 0);
}

/// The head of a page one has gone to: the way back, its name in the middle.
fn head(p: &mut Pen, title: &str) {
    p.disc(Hit::Back, "left", 20., HEADS[0], HEAD_TOP);
    p.title(title);
}

impl Agent {
    /// The page one talks on is to be seen, from somewhere else: its ring comes softly where it stands, then what is said and the bar. Nothing of that if this page is what
    /// one comes back to.
    pub(crate) fn opens_talk(&mut self) {
        let v = &mut self.composer.view;
        let there = !v.reads && v.voice.get().value() > 0.99 && *v.scene.borrow() == Some(Scene::Talk);
        v.reads = false;
        if !there && !motion::reduced() {
            v.opens.set(Opens::Soon(Brings::All));
        }
        stand(self);
        self.dirty = true;
    }
    /// This page was asked for in another application, and one sees it come: it is there as it is at rest before anything of it is seen, its keyboard with it.
    pub(crate) fn opens_page(&mut self) {
        if !on() || self.sheet.is_some() {
            return;
        }
        stand(self);
        if !motion::reduced() {
            self.composer.view.opens.set(Opens::Soon(Brings::Ring));
        }
        self.dirty = true;
    }
    /// A talk goes on, and it is read along in the chat: what is said stands in the field until it is understood.
    pub(crate) fn reads_along(&self) -> bool {
        self.home_session && self.composer.view.reads && !self.composer.typing
    }
    pub(crate) fn joins(&self) -> bool {
        self.rejoin || !self.paired()
    }

    fn roll<T>(&self, which: Roll, with: impl FnOnce(&mut fp::scroll::Scroller) -> T) -> T {
        match which {
            Roll::Talk => with(&mut self.composer.log.borrow_mut().scroll),
            Roll::List => with(&mut self.composer.view.list.borrow_mut()),
        }
    }

    /// The keyboard that is up has this of a touch, which is read where its keys are drawn.
    fn page_keys(&mut self, kind: u16, x: f32, y: f32) -> Vec<Key> {
        let before = self.sought_before();
        let edit = &mut self.composer;
        let up = if edit.view.seeking { edit.view.seeks.get().value() } else { edit.kb.get().value() };
        let (x, y) = (fp::px(x), fp::px(y - (1. - up).clamp(0., 1.) * compose::keys_go()));
        let View { seeking, search_keys, .. } = &mut edit.view;
        if *seeking { search_keys.touch(kind, x, y, &before) } else { edit.keys.touch(kind, x, y, &edit.draft) }
    }

    /// A finger came down at (x, y) on a page.
    pub(super) fn page_down(&mut self, x: i32, y: i32, t_us: u64) {
        let at = (x as f32 / fp::SCALE, y as f32 / fp::SCALE);
        let now = Instant::now();
        self.dirty = true;
        // (a tap changed the page, and the new one has not been drawn yet: this touch was meant for the old one, too. The keys that are up and stay are the same on both: a letter right after a message was sent is one)
        let keys = self.composer.view.under(at.0, at.1).is_some_and(|t| t.hit == Hit::Keys) && (self.composer.typing || self.composer.view.seeking);
        if !self.composer.view.fresh.get() && !keys {
            self.composer.view.finger = None;
            return;
        }
        // (the signs of an answer go with any touch but one on them)
        let v = &mut self.composer.view;
        let on = v.under(at.0, at.1);
        let theirs = |t: &Target| v.signs_of.borrow().as_ref().is_some_and(|of| matches!(&t.hit, Hit::Copy(text) | Hit::Say(text) if text == of));
        let had = v.signs_out && !on.as_ref().is_some_and(theirs);
        v.signs_out &= !had;
        v.signs_due = None;
        let t = fp::scroll::stamp(t_us, now);
        // (how hard she thinks is a slider: the finger has it from the first moment on)
        if self.hard_down(on.as_ref(), at, t, now) {
            self.composer.view.finger = None;
            return;
        }
        // (what the edge keeps of a chat is over everything in the list)
        if self.slip_grabs(x, y, t) {
            self.composer.view.finger = Some(Finger { from: at, last: at, on: None, rolls: None, rolling: false, keys: false, off: true, signs: had });
            return;
        }
        if self.hold_down(at, now) {
            return;
        }
        let mut finger = Finger { from: at, last: at, on: None, rolls: None, rolling: false, keys: false, off: false, signs: had };
        if on.as_ref().is_some_and(|t| t.hit == Hit::Keys) {
            // the keyboard has the touch down to its lift: a letter is written and a message sent as it lifts, delete at once
            let typed = self.page_keys(violet::device::TOUCH_DOWN, at.0, at.1);
            finger.keys = true;
            self.composer.view.finger = Some(finger);
            for key in typed {
                self.page_key(key);
            }
            return;
        }
        if self.catches(at, t) {
            self.composer.view.finger = self.composer.view.pulled().then_some(Finger { off: true, ..finger });
            return;
        }
        self.pull_down(at.0, at.1, t);
        finger.rolls = self.composer.view.rolls(at.0, at.1);
        finger.rolling = finger.rolls.is_some_and(|which| self.roll(which, |s| s.down(at.1, t, now)));
        // (a chat's row can be pushed)
        self.slip_down(on.as_ref().filter(|_| !finger.rolling), x, y, t);
        finger.on = on.filter(|_| !finger.rolling);
        let hit = finger.on.as_ref().map(|t| t.hit.clone());
        let edit = &mut self.composer;
        if hit == Some(Hit::Pour) {
            edit.view.pour_down(at.1, now);
        }
        edit.held = hit.filter(|h| !matches!(h, Hit::Beside | Hit::Nothing));
        if let Some(key) = edit.held.as_ref().filter(|h| !matches!(h, Hit::Field | Hit::Pour)) {
            // (the white key of a talk is one key, whatever it says)
            let key = if *key == Hit::End { &Hit::Stop } else { key };
            edit.view.touch.borrow_mut().down(key.clone());
            if key.is_alive() {
                edit.view.alive.borrow_mut().down(key.clone(), at.0, at.1);
            }
        }
        // (what stands in a list is only felt when it is chosen: a finger that scrolls lands on it too)
        if edit.held.as_ref().is_some_and(|h| !matches!(h, Hit::Chat(_) | Hit::Build(_) | Hit::Offer | Hit::Choose(_) | Hit::App(_) | Hit::Tip(_) | Hit::Field | Hit::Steps(_) | Hit::Works(_) | Hit::Pour)) {
            fp::feel::haptic("press");
        }
        edit.view.finger = Some(finger);
    }

    pub(super) fn page_move(&mut self, x: i32, y: i32, t_us: u64) {
        let at = (x as f32 / fp::SCALE, y as f32 / fp::SCALE);
        // (a finger on the keyboard is the keyboard's from the first moment to the last, whatever else goes on)
        if let Some(finger) = self.composer.view.finger.as_mut().filter(|f| f.keys) {
            finger.last = at;
            let typed = self.page_keys(violet::device::TOUCH_MOVE, at.0, at.1);
            for key in typed {
                self.page_key(key);
                self.dirty = true;
            }
            // (one that only rests there changes nothing one could see)
            let keys = if self.composer.view.seeking { &self.composer.view.search_keys } else { &self.composer.keys };
            self.dirty |= !keys.is_drawn();
            return;
        }
        if self.hard_move(at, fp::scroll::stamp(t_us, Instant::now())) || self.hold_move(at, Instant::now()) {
            return;
        }
        let Some(mut finger) = self.composer.view.finger.take() else { return };
        finger.last = at;
        let t = fp::scroll::stamp(t_us, Instant::now());
        if self.slip_move(&finger, x, y, t) {
            // (the row has it: whatever it came down on is let go of, and the list stays)
            finger.off = true;
            finger.rolls = None;
            let v = &mut self.composer.view;
            v.touch.borrow_mut().up();
            v.list.borrow_mut().cancel(Instant::now());
            v.finger = Some(finger);
            self.composer.held = None;
            return;
        }
        if self.pull_move(at.0, at.1, t) {
            // (what it came down on is let go of, whatever that is)
            finger.off = true;
            self.composer.view.pour_up(true, Instant::now());
            self.composer.view.touch.borrow_mut().up();
            self.composer.view.alive.borrow_mut().up();
            self.composer.view.finger = Some(finger);
            return;
        }
        let (dx, dy) = (at.0 - finger.from.0, at.1 - finger.from.1);
        if self.composer.view.pour.get().held.is_some() {
            finger.off |= dy.abs() > tokens::gesture::SLOP;
            self.composer.view.pour_move(at.1);
            self.composer.view.finger = Some(finger);
            self.dirty = true;
            return;
        }
        if let Some(which) = finger.rolls {
            finger.rolling |= dy.abs() > tokens::gesture::SLOP && dy.abs() >= dx.abs();
            let t = fp::scroll::stamp(t_us, Instant::now());
            self.roll(which, |s| if finger.rolling { s.moved(at.1, t) } else { s.sample(at.1, t) });
            self.dirty |= finger.rolling;
        }
        // a key is only left well beside it, or on another one; a finger that comes back has it again
        if let Some(on) = &finger.on {
            let beside = |hit: Option<Hit>| hit.is_none_or(|h| h == on.hit || matches!(h, Hit::Beside | Hit::Nothing | Hit::Field));
            // (and clearly across a list it is a swipe, also where no page lies under this one)
            let across = (finger.rolls.is_some() || matches!(on.hit, Hit::Tip(_))) && fp::back::across(dx, dy);
            finger.off = finger.rolling || across || !(on.holds(at.0, at.1) || on.near(at.0, at.1, ROOM) && beside(self.composer.view.at(at.0, at.1)));
            let held = (!finger.off).then(|| on.hit.clone()).filter(|h| !matches!(h, Hit::Beside | Hit::Nothing));
            if on.hit.is_alive() {
                let mut alive = self.composer.view.alive.borrow_mut();
                if finger.off {
                    alive.leave();
                } else if !motion::reduced() {
                    alive.moved(at.0, at.1);
                }
            }
            let mut touch = self.composer.view.touch.borrow_mut();
            if finger.rolling {
                touch.up();
            } else if self.composer.held != held {
                if finger.off { touch.leave() } else { touch.back() }
            }
            drop(touch);
            self.dirty |= self.composer.view.stirs.get() == 0;
            if self.composer.held != held {
                self.composer.held = held;
                self.dirty = true;
            }
        } else {
            finger.off |= dx.abs().max(dy.abs()) > tokens::gesture::SLOP;
        }
        self.composer.view.finger = Some(finger);
    }

    /// The finger lifted, and what it pressed is done. Always true: a page answers its touches itself.
    pub(super) fn page_up(&mut self, t_us: u64) -> bool {
        let now = Instant::now();
        if let Some(finger) = self.composer.view.finger.take_if(|f| f.keys) {
            for key in self.page_keys(violet::device::TOUCH_UP, finger.last.0, finger.last.1) {
                self.page_key(key);
            }
            self.dirty = true;
            return true;
        }
        if self.hard_up(now) || self.hold_up(now) {
            return true;
        }
        if self.slip_up(fp::scroll::stamp(t_us, now)) {
            self.composer.view.finger = None;
            return true;
        }
        let pulled = self.pull_up(violet::frame::time());
        self.composer.held = None;
        self.composer.view.touch.borrow_mut().up();
        self.composer.view.alive.borrow_mut().up();
        self.dirty = true;
        let Some(finger) = self.composer.view.finger.take() else { return true };
        if self.composer.view.pour.get().held.is_some() {
            self.composer.view.pour_up(finger.off, now);
            return true;
        }
        if let Some(which) = finger.rolls {
            let t = fp::scroll::stamp(t_us, now);
            self.roll(which, |s| if finger.rolling && !pulled { s.up(t, now) } else { s.cancel(now) });
        }
        if pulled || finger.rolling || finger.off {
            return true;
        }
        match finger.on {
            // (what went away under the finger is not there to be done any more. The white key ends the talk if it said so as the finger
            // came down, even if she begins to answer meanwhile)
            Some(on) if self.composer.view.there(&on.hit) || on.hit == Hit::End && self.composer.view.there(&Hit::Stop) => {
                // (the list of who answers comes out of the key in the field, also where another one opened it: that one stays where it is)
                self.composer.view.touched.set(Some(menus::Out::key(on.at, &on.hit)).filter(|_| on.hit != Hit::Pick));
                self.composer.view.came_of.replace(Some(on.hit.clone()));
                // (a tap on what is written has its place already: `hold_up`)
                if on.hit == Hit::Field && self.composer.dictation.is_none() {
                    self.composer.gather();
                }
                self.chosen(on.hit)
            }
            Some(_) => {}
            // beside everything: the keyboard goes; and an answer that was touched shows what one can do with it
            None => {
                let wrote = self.composer.typing || self.composer.view.seeking;
                (self.composer.typing, self.composer.view.seeking) = (false, false);
                if !wrote && !finger.signs {
                    self.composer.view.signs_due = self.answer_at(finger.last, now).map(|text| (text, now + SIGNS_WAIT));
                }
            }
        }
        true
    }

    /// The answer whose words stand there, if it is not the newest one, which has its signs anyway.
    fn answer_at(&self, (x, y): (f32, f32), now: Instant) -> Option<String> {
        let n = self.composer.view.hold.borrow().said_at(x, y)?;
        let items = talk::what(self, &scene(self), now).items;
        let own = items.iter().skip(n + 1).take(1).any(|i| matches!(i, items::Item::Acts(..)));
        match items.into_iter().nth(n) {
            Some(items::Item::Its(text, _)) if !own => Some(text.into_owned()),
            _ => None,
        }
    }
    /// They come, if nobody touched again meanwhile.
    pub(super) fn step_signs(&mut self, now: Instant) {
        let v = &mut self.composer.view;
        if v.signs_due.as_ref().is_some_and(|d| now >= d.1) {
            let text = v.signs_due.take().map(|d| d.0);
            if *v.signs_of.borrow() != text {
                v.signs_in.set(motion::Slide::at(0.));
            }
            *v.signs_of.borrow_mut() = text;
            v.signs_out = true;
            self.dirty = true;
        }
    }

    /// The finger was taken away: nothing stays held.
    pub(super) fn page_let_go(&mut self) {
        self.hold_let_go();
        self.page_drops(Instant::now());
    }
    /// What the page held for the finger is let go of: another one has it.
    fn page_drops(&mut self, now: Instant) {
        let edit = &mut self.composer;
        edit.view.hard.get_mut().drops(now);
        edit.view.taken.get_mut().close();
        edit.held = None;
        edit.view.touch.borrow_mut().up();
        edit.view.alive.borrow_mut().up();
        if edit.view.finger.take().is_some_and(|f| f.keys) {
            // (the keyboard hears no more of it: no key stays down)
            edit.keys.cancel();
        }
        edit.view.pour_up(true, now);
        // (a page that was under the finger stays)
        if edit.view.pull.as_ref().is_some_and(|p| !p.let_go()) {
            edit.view.no_pull();
        }
        edit.view.search_keys.cancel();
        edit.view.list.borrow_mut().cancel(now);
        edit.log.borrow_mut().scroll.cancel(now);
    }

    /// A key of the keyboard, for the field that is open.
    pub fn page_key(&mut self, key: Key) {
        if !self.composer.view.seeking {
            return self.typed_key(key);
        }
        let v = &mut self.composer.view;
        if v.search_keys.emoji_search_input(key) {
        } else if key == Key::Go {
            v.seeking = false;
        } else {
            self.sought_key(key);
        }
        self.dirty = true;
    }

    /// The keyboard of the search repeats a held delete, as the other one does.
    pub(super) fn page_keys_tick(&mut self, now: Instant) {
        // (the page went on without its keyboard while a finger was on a key, or a menu of it stood)
        if !self.composer.typing && !self.composer.view.seeking && (self.composer.keys.pressed.is_some() || self.composer.keys.reaches_over()) {
            self.composer.keys.cancel();
        }
        if self.composer.view.seeking {
            let (keys, redraw) = self.composer.view.search_keys.tick_at(now);
            for key in keys {
                self.page_key(key);
            }
            self.dirty |= redraw;
        }
    }

    /// What was touched is done.
    pub(crate) fn chosen(&mut self, hit: Hit) {
        #[cfg(test)]
        self.composer.view.done.push(hit.clone());
        self.composer.view.fresh.set(false);
        self.dirty = true;
        if matches!(hit, Hit::Chat(_) | Hit::Build(_) | Hit::Offer | Hit::Choose(_) | Hit::App(_) | Hit::Tip(_) | Hit::Change | Hit::Begin) {
            fp::feel::haptic("tick");
        }
        match hit {
            // (the slider has its finger from the first moment to the last: hard.rs)
            Hit::Nothing | Hit::Keys | Hit::Rolls(_) | Hit::Level => {}
            Hit::Beside | Hit::No => {
                self.composer.view.close()
            }
            Hit::Back => self.go_back(),
            Hit::Chats => {
                self.composer.typing = false;
                self.composer.view.search.clear();
                self.composer.view.go(Page::Chats)
            }
            Hit::Mac => {
                self.composer.typing = false;
                self.composer.view.go(Page::Mac)
            }
            Hit::New | Hit::Begin => {
                // (whatever stands there goes: also what only Violet said, what went wrong, and what is being built)
                let bare = self.lines.is_empty() && self.partial.is_none() && self.chat.pending.is_empty() && self.chat.error.is_empty() && self.chat.plan.is_none() && self.composer.view.outcome.is_none() && !talk::busy(self);
                let works = self.activity == Activity::Building;
                self.composer.view.home();
                // (what was begun in the old one belongs to it: a new chat starts empty)
                self.composer.wipe();
                self.composer.message.clear();
                self.composer.typing = false;
                if let Some(picture) = self.composer.view.picture.take() {
                    let _ = std::fs::remove_file(picture.path);
                }
                if !bare {
                    self.new_conversation();
                }
                self.composer.view.elsewhere = works;
            }
            Hit::Search => self.composer.view.seeking = true,
            Hit::Clear => {
                let v = &mut self.composer.view;
                if v.search.is_empty() {
                    v.seeking = false;
                }
                v.search.clear();
                v.taken.get_mut().forgets();
                v.list.borrow_mut().set(0.);
            }
            Hit::Chat(id) => {
                let v = &mut self.composer.view;
                v.home();
                v.back = vec![Page::Chats];
                v.leads(true);
                if id != self.chat.conversation {
                    v.old = Some(id);
                }
                self.composer.log.borrow_mut().at_end = true;
            }
            Hit::Build(id) => {
                self.composer.log.borrow_mut().at_end = true;
                self.composer.view.go(Page::Build(id))
            }
            Hit::Offer => self.composer.view.go(Page::Offer),
            Hit::Steps(did) => self.composer.view.float = Some(Float::Steps(did)),
            Hit::Works(_) => {
                self.composer.view.works.get_mut().turns(violet::frame::time());
                self.dirty = true;
            }
            Hit::Orb | Hit::Tip(_) | Hit::Again | Hit::Field | Hit::Plus | Hit::Mic | Hit::Go | Hit::Drop | Hit::When(_) | Hit::Change | Hit::App(_) | Hit::Untag | Hit::Pick | Hit::Mute | Hit::Stop | Hit::End => self.chosen_writing(hit),
            Hit::Copy(_) | Hit::Say(_) | Hit::BuildIt | Hit::Differently | Hit::NoPicture | Hit::Photo | Hit::Screen | Hit::Shoot | Hit::Allow(_) | Hit::Discard(_) | Hit::See(_) | Hit::SeeOffer | Hit::ChangeOffer | Hit::ToStore(_) | Hit::ChangeIt(_) | Hit::Pour | Hit::Side(_) => self.chosen_more(hit),
            Hit::Install | Hit::TryIt | Hit::NotNow | Hit::Retry | Hit::Leave | Hit::Open(_) | Hit::Different | Hit::Restart | Hit::Settings => self.chosen_foot(hit),
            Hit::Read | Hit::Show | Hit::Wifi | Hit::Local | Hit::Cancel | Hit::Start | Hit::Awake(_) | Hit::Ask(_) | Hit::Who | Hit::Choose(_) | Hit::Unpair | Hit::Yes => self.chosen_mac(hit),
        }
    }

    /// The way back from a page: from the camera or the code it ends what they began.
    fn go_back(&mut self) {
        if self.composer.view.page == Page::Scan {
            self.stop_scan();
        }
        self.stop_photo();
        let from = self.composer.view.page;
        self.composer.view.go_back();
        if matches!(from, Page::Wish | Page::Apps) {
            self.no_wish();
        }
        self.composer.log.borrow_mut().at_end = true;
        if self.rejoin && !matches!(self.composer.view.page, Page::Scan | Page::Show) {
            self.stay_with_this_mac();
        }
    }
}
