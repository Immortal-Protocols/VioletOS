//! What the top edge says, when, and what a finger does with it. No screen and no system in here: news comes in as lines
//! (runtime/open/topedge.rs), what is to be done goes out as the system's own command lines, and time is a number of
//! seconds, so all of it is tested on the Mac (tests.rs).
//!
//! What may stand there, the more urgent first: the volume while its keys are pressed; a question; a message, one after the
//! other, a few seconds each; what goes on, as a small word beside the camera. What was a message and is still worth
//! something afterwards lies in what a finger pulls down.
use crate::{
    beside::Beside,
    card,
    cloth::{self, Stop},
    draw::Hit,
    find::Finds,
    arrange::{self, Arrange},
    controls::{Does, ALL, NIGHT},
    power::Power,
    her::{self, Her},
    isle,
    liquid::{self, Liquid, Shape},
    panel::{self, Panel, Plan},
    phone::{Facts, Radio},
    see::See,
    thumb::{self, Did, Thumb},
};
use std::{
    collections::VecDeque,
    rc::Rc,
    time::{Duration, Instant},
};
use violet::{
    device::{Event, TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP},
    faceplate::{
        made::Growing,
        ring::Mode,
        grip,
        slider::{Slider, CARD, LINE, STEPS, THICK},
        spring::{smoothstep, spring, Motion, Tracker},
        taken::{self, Taken},
        tokens::Spring,
        touch::{Pressed, Touch},
        Typography,
    },
    top::{Say, What, With},
    Rect,
};

mod talk;

/// How long a message stays, that it charges, the volume, a timer that was just started, and what is told of a copy.
const STAYS: f64 = 4.8;
const CHARGE_STAYS: f64 = 2.4;
/// The cable is out only once it has been for so long: a plug that is moved is not plugged in anew.
const UNPLUGGED: f64 = 5.0;
const VOLUME_STAYS: f64 = 1.2;
/// The app is built: her ring closes, or its flower goes to its bloom, fast (her.rs), stands so for so long, and then what came of it is said. (It is not waited for longer than this.)
const STANDS_WHOLE: f64 = 0.8;
const BLOOMS_AT_MOST: f64 = 3.0;
const HASTE: f32 = 3.0;
const UNHURRIED: f32 = 1.7;
const BEHIND: f32 = 0.12;
/// Slower than this (of the whole in a second) nobody sees that what grows is drawn less often than the panel shows a picture.
const SLOW: f32 = 0.012;
/// Nobody holds one of its keys for so long: that it was let go of was not heard.
const KEY_LOST: f64 = 20.0;
/// A press so short that nobody saw the key down is shown as one of this length (s).
const SHORT: f64 = 0.09;
/// For so long (s) after the last of it what a finger set may still be on its way back as news.
const ASKED: f64 = 0.6;
const TIMER_STAYS: f64 = 2.6;
/// A word that says that something is done ("Copied") is of no more use after that. (26 December, the owner: "pop-ups should stay based on what
/// they do, if you have a timer, that one can run up top while the timer goes, but for copied feedback we don't need that there for infinity,
/// after 3 sec it can smoothly leave". It stayed until something else was said: only a large card had an end.)
const DONE_STAYS: f64 = 3.0;
/// A timer that ended calls for a minute.
const CALLS: f64 = 60.0;
const CALLS_EVERY: f64 = 2.0;
/// Kept in what is pulled down, the newest first; as many of them as can be seen.
const KEPT: usize = 12;
pub const TILES: usize = 5;
/// The night light's key is a slider once it was held for so long; let go, the slider stays for a moment.
const HOLDS: f64 = 0.36;
/// The power sign has to be held for so long: nobody does that by accident.
const OFF_HOLDS: f64 = 0.62;
const WARM_STAYS: f64 = 1.8;
/// A finger this far from where it came down has left its key.
const LEAVES: f32 = 46.0;
/// Pulled so far, the keys come behind it (cloth.rs); let go before, it comes from here on (with the speed it had).
const TAKES: f32 = 60.0;
const COMES_LET_GO: f32 = 130.0;
/// Let go on its way down, it goes on past this share of the way, or thrown at this speed (points a second); on its way up the same.
const GOES_ON: f32 = 0.36;
const THROWN: f32 = 480.0;
/// Let go so far under the first stop, where most of what stands in it has gone out, all of it is hers. Down here it is even while the finger is still on it: it goes on as fast as the
/// finger was. (It leapt away from the finger 132 under the first stop: "the animation of pulling down agent is fast, rigid".)
const HERS_LET_GO: f32 = 80.0;
/// As it comes down it is no shorter than this for that: with little in it a pull like any other went far enough to be hers.
const SHORTEST: f32 = 347.0;
const HERS: f32 = 600.0;
/// Her page has opened under the black by then; it is not waited for longer than this. Then it comes out of the black, softly, her large ring
/// where that stands: nothing of the edge's own travels there. (26 December, the owner: "I'd rather have the larger agent ring appear
/// smoothly, instead of moving to that"; and of the two rings that were laid over each other: "a slight glitch that glitches the agent ring
/// between states".)
const HER_PAGE_IN: f64 = 0.46;
const HER_PAGE_LATEST: f64 = 1.8;
const REVEALS: f64 = 0.40;
const VIOLET: &str = "/apps/agent";
const HOME: &str = "/apps/home";
/// It is asked for so long whether what is tried stays; and once Keep was touched the word of it stands there with its check for so long.
const TRIED_STAYS: f64 = 6.0;
const STAYS_NOW: f64 = 1.1;
/// Home has been there for so long before what is tried shows itself, and that is as if a finger had thrown it so fast; it is asked so long after that has gone again; and of what is
/// seen anyway (icons) once one has looked at it.
const SHOWS: f64 = 0.75;
const SHOWN: f32 = 700.0;
const ASKS: f64 = 0.35;
const SEES: f64 = 1.8;

const HIDE: Spring = spring(0.42, 0.92);
const BACK: Spring = spring(0.40, 0.92);
/// What a tile is called that was thrown out for good, on its way under the edge: whoever takes back what it said has nothing to take back any more.
const GONE: &str = ".gone";
/// A new tile gets clear while the others make room for it.
const TILE_COMES: Spring = spring(0.34, 1.0);
const BACK_SOFT: Spring = spring(0.34, 1.0);
/// From one word beside the camera to another: the old one goes out of focus where it stands, and once next to nothing is left of it the new one gets clear in its own place; the black goes to its new width all the while, on one spring
/// that does not swing (`her::GOES`), from where it is and as fast as it was, and her sign with it. All of it takes half a second. (872, the owner, 28 December: "it's just glitching. The liquid should move very smoothly with nice easing",
/// and of the words: "it just cuts"; and of the same in 0.36 s, 910: "this is good, but the transition can take a bit more time and therefore be smoother".) A word that comes out of nothing, and the last one that goes, take less.
const WORD_COMES: Spring = spring(0.25, 1.0);
const WORD_GOES: Spring = spring(0.17, 1.0);
const NEXT_COMES: Spring = spring(0.38, 1.0);
const LAST_GOES: Spring = spring(0.30, 1.0);
const NEXT_AFTER: f32 = 0.13;
/// Words that come faster after each other than this are gathered: only the last is said. And where one goes and the next is said so soon after it, nothing closes between the two.
const GATHERS: f64 = 0.35;
const BETWEEN: f64 = 0.12;
/// A card's coming and going (its opacity, its focus).
const COME: Spring = spring(0.34, 1.0);
/// What stands in the volume's card is there sooner, while the end of its line is on its way still.
const COMES_LOUD: Spring = spring(0.20, 1.0);
/// The speaker is crossed out, or not any more.
const SILENCES: Spring = spring(0.20, 1.0);
/// Over this share of the line's way, its last, the sign beside it goes over into silence, with the finger. (The volume has fifteen steps: the first one is louder than this.)
const QUIETEST: f32 = 0.062;
const GO: Spring = spring(0.14, 1.0);
const ALL_GOES: Spring = spring(0.30, 1.0);
/// What Violet says of itself (Listening, Thinking, Working) leads to it by a touch, and by a pull: any way down is enough when it is let go
/// (25 December, the owner: "if you pull down that on the agent thing, it should also open the agent"), but not on the way back up.
const TO_VIOLET: f32 = 4.0;

/// What stands in a card.
#[derive(Clone, Debug, PartialEq)]
pub enum Stands {
    Said(Say),
    /// The same thing small, beside the camera.
    Small(Say),
    Volume,
    /// It charges: a sign and the figure, and nothing larger comes of it. (26 December, the owner: "I do not like the big charging feedback, the small one with the
    /// lightning bolt is enough".) Low: how long yet, and a key.
    Plugged { level: i32 },
    Low { level: i32, line: String, key: bool },
}

impl Stands {
    pub fn small(&self) -> bool {
        card::is_bead(self)
    }
    /// How far the work it tells of is, 0 to 1.
    pub fn share(&self) -> Option<f32> {
        let (Stands::Said(s) | Stands::Small(s)) = self else { return None };
        match s.what {
            What::Note { share: Some(p), .. } | What::Word { with: With::Share(p), .. } => Some(p as f32 / 100.0),
            _ => None,
        }
    }
    /// It says that Violet hears.
    pub fn talk(&self) -> bool {
        matches!(self, Stands::Said(s) | Stands::Small(s) if s.talk)
    }
    fn stays(&self) -> Option<f64> {
        match self {
            Stands::Volume => Some(VOLUME_STAYS),
            Stands::Plugged { .. } => Some(CHARGE_STAYS),
            Stands::Said(s) | Stands::Small(s) if done(s).is_some() => done(s),
            Stands::Said(s) if s.stay_s > 0 => Some(s.stay_s as f64),
            Stands::Said(Say { what: What::Timer { .. }, .. }) => Some(TIMER_STAYS),
            Stands::Said(Say { what: What::Try { .. }, .. }) => Some(TRIED_STAYS),
            Stands::Said(Say { what: What::Ask { .. }, .. }) | Stands::Small(_) => None,
            Stands::Said(Say { what: What::Word { .. }, .. }) => None,
            _ => Some(STAYS),
        }
    }
}

/// How long a word stands there that does not say what goes on, but that something is done. (None: it is another.)
fn done(s: &Say) -> Option<f64> {
    match s.what {
        // (for a second: that a key was heard)
        What::Word { with: With::Check, .. } if s.stay_s == 1 => Some(STAYS_NOW + 0.2),
        What::Word { with: With::Check, .. } => Some(DONE_STAYS.max(s.stay_s as f64)),
        What::Word { .. } if s.stay_s > 0 => Some(s.stay_s as f64),
        _ => None,
    }
}

/// How long after the touch an Undo is told: the liquid is home by then.
const GOES_FIRST: f64 = 0.42;
/// How long a page takes to turn dark or light under what is pulled down: it draws itself, and fades (violet's turn.rs).
const TURNS: f64 = 0.8;
/// When it is asked what the page under it is like, after another app came in front: soon, and twice more, each so long after the
/// one before, for one that needs its time for a first page.
const GROUNDS: [f64; 3] = [0.45, 0.9, 2.2];

/// One thing in the liquid, coming, standing or going.
pub struct Card {
    pub key: String,
    pub stands: Stands,
    /// 0 not there, 1 there and sharp.
    pub here: Motion,
    wait: f32,
    /// It is a word that comes in another one's place, or that another one comes for.
    turns: bool,
    pub since: f64,
    /// How far what she makes is seen to be (the sign "made").
    pub grown: Growing,
    /// Since when its Keep is touched: a check comes in the place of that.
    pub kept: Option<f64>,
    /// Since when the light runs through her words: it goes on from one to the next.
    pub shines: f64,
}

impl Card {
    /// The sign before its words, and what that may be drawn of.
    pub fn sign(&self) -> Option<(&str, &str)> {
        match &self.stands {
            Stands::Said(Say { sign, what: What::Note { title, .. }, .. }) if !sign.is_empty() => Some((sign, title)),
            _ => None,
        }
    }
    /// One that stands there, of no news.
    pub fn still(stands: Stands) -> Self {
        let grown = Growing::at(stands.share().unwrap_or(1.0));
        Card { key: String::new(), stands, here: Motion::at(1.0), wait: 0.0, turns: false, since: 0.0, grown, kept: None, shines: 0.0 }
    }
}

/// A tile of what is pulled down.
#[derive(Clone, Debug)]
pub struct Tile {
    pub key: String,
    pub stands: Stands,
    /// The time it came, as it is written.
    pub at: String,
    /// The app it is of, if one notified.
    app: String,
    /// Its own for as long as it lives, wherever it lies.
    pub id: usize,
    /// Where it is on its way to its place (`Edge::lying` says how far down that is, where others close up over it), and how much of it there is yet.
    pub y: Motion,
    pub comes: Motion,
    fresh: bool,
    pub grown: Growing,
    /// Since when its Keep is touched: a check stands in the place of that, and then it goes.
    pub kept: Option<f64>,
}
/// A tile that was thrown out, and that the edge keeps for as long as one can have it back: on which side, the place it had and has by now, and how far down that went meanwhile.
struct Thrown {
    tile: Tile,
    side: usize,
    from: usize,
    at: usize,
    y: Motion,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum On {
    /// The edge, or what hangs from it.
    Edge,
    /// All of it, pulled down.
    Panel,
    /// The volume at the side.
    Beside,
    /// The island, on its way to be opened or open.
    Isle,
    Slider(usize),
    Tile(usize),
    /// What the edge keeps of what was thrown out: it is pulled out again.
    Kept,
    /// The search is on its way to Home: a touch changes nothing of that, a pull has it back.
    Found,
}

/// What somebody tries comes by itself, once: nobody is told where to pull. Then it is asked. (27 December, the owner: "the at your thumb is not really working, because I don't see the
/// agent there".)
#[derive(Clone, Copy, PartialEq, Debug)]
enum Shows {
    /// The control center comes down; she opens at the foot of the glass.
    Keys,
    Her,
    /// The word of it at the edge opens into its two keys, when Home has been free for so long.
    Asks(f64),
}

struct Finger {
    on: On,
    x0: f32,
    y0: f32,
    x: f32,
    y: f32,
    h0: f32,
    hit: Option<Hit>,
    moved: bool,
    /// It lies beside the key it came down on: let go here, nothing happens.
    out: bool,
    gone: bool,
    /// It came down on what Violet says of itself: a pull leads there, not to the keys.
    violet: bool,
    /// It pulls all of it down out of the edge (or else it was down already).
    fresh: bool,
    /// It caught what was on its way up again: `h0` is where that was.
    caught: bool,
    track: Tracker,
}

/// What goes on: under its key, with the message it was at first already seen or not.
struct Lasting {
    key: String,
    say: Say,
    small: bool,
    /// Put away by its owner: it is in what is pulled down, not at the edge.
    away: bool,
    /// It is of use until then (`done`).
    until: Option<f64>,
    /// Its tile was thrown out of what is pulled down: there is none until it is something else.
    out: bool,
}

/// Nothing of the glass.
const NOTHING: Rect = Rect::new(0, 0, 0, 0);
/// A place of the glass in device pixels, as a touch has it.
fn at(points: f32) -> i32 {
    (points * 2.0).round() as i32
}
/// It is counted from another place from now on, and moves on as it did.
fn goes_by(m: &mut Motion, by: f32) {
    (m.value, m.target) = (m.value + by, m.target + by);
}

pub struct Edge {
    /// To measure what stands in it: its size is that of its words.
    pub f: Rc<Typography>,
    pub liquid: Liquid,
    /// The search on its way to Home's.
    pub finds: Finds,
    /// The phone is to be switched off, or to start again: all of the glass is black, and that stands in it.
    pub power: Option<Power>,
    /// All of the glass was black for that: what stood in it before does not come again as it goes up, and her ring does not either.
    bare: bool,
    /// What stands in the control center, and where; and that one puts it together another way.
    pub arrange: Arrange,
    /// It was written down then: what the phone says of it before that is not news. And how loud it was before it was silent.
    wrote: Option<f64>,
    loud: Option<f32>,
    now: f64,
    pub card: Option<Card>,
    pub old: Vec<Card>,
    until: Option<f64>,
    lasting: Vec<Lasting>,
    /// What else goes on, in the drop beside the bead; and which of the two somebody wanted in front.
    pub second: Option<(String, Say)>,
    chosen: Option<String>,
    /// What Violet does on the screen: she looks, she touches.
    pub see: See,
    /// She sits at the thumb, or a finger pulls her up from below, where somebody has the one or the other from the OS Store; there is room for her at Home's foot (Home says so); and when something was chosen there.
    pub thumb: Thumb,
    pub at_thumb: bool,
    /// The volume beside its keys; and somebody has the one from the OS Store that comes in a card at the camera.
    pub beside: Beside,
    pub loud_card: bool,
    /// Her sign beside a word: one thing, whatever the word is.
    pub her: Her,
    /// When what was said meanwhile is looked at; and when the word that is not said any more goes.
    gathers: Option<f64>,
    rests_at: Option<f64>,
    /// The island was opened one step ago.
    isle_was: bool,
    /// Her page was asked for from the opened island: since when.
    to_her: Option<f64>,
    pub from_below: bool,
    foot: bool,
    chose: f64,
    /// Talk was touched, or ended (talk.rs).
    talk: talk::Talk,
    waiting: VecDeque<(String, Stands)>,
    /// What is tried is yet to show itself, or to ask; and when it does (None: something is in its way, or Home is not there).
    shows: Option<(Shows, Option<f64>)>,
    pub open: bool,
    /// Since when all of it is hers: her page opens under it; and since when the black goes from it.
    hers: Option<f64>,
    reveals: Option<f64>,
    /// How much of what stands in it when all of it is down is there, beside what the edge says (cloth.rs `clear`): at once when it comes, and gone before a card is.
    all: Motion,
    pub panel: Panel,
    pub tiles: Vec<Tile>,
    /// The keys a finger is on, or that still swing.
    pub touch: Touch<Hit>,
    pressing: bool,
    pub bright: Slider,
    pub volume: Slider,
    /// How silent it is, 0 to 1: its sign is crossed out by as much; and that this was another one frame ago.
    silent: (Motion, bool),
    /// One of its keys is down: which way that goes, and when it was heard of last.
    key: Option<(f32, f64)>,
    /// How warm the night light is; when its key, held, turns into that slider, and when that goes again.
    pub warm: Slider,
    hold: Option<f64>,
    warm_until: Option<f64>,
    /// An Undo that was touched, and when it is told.
    late: Option<(f64, String)>,
    /// What is built is done, and stands there yet: since when, and since when it is whole. And something that is seen grows.
    blooms: Option<(f64, Option<f64>)>,
    grows: bool,
    /// What was set last by a finger here: it comes back once as news.
    sent: [i32; 3],
    /// Every loudness a finger set lately, and when: they come back as news (`loud`).
    asked: VecDeque<(i32, f64)>,
    /// When the line is let go of by a key that was too short to be seen.
    lifts: Option<f64>,
    volume_max: i32,
    finger: Option<Finger>,
    /// The way of a finger while she is at the thumb.
    track: Tracker,
    /// What is thrown out of what lies there goes under the edge, on the left and on the right, and that keeps the last one (panel.rs `under`); what of it is another picture than one frame ago, and how often it was; and how many
    /// tiles there have been.
    pub under: [Taken; 2],
    thrown: Option<Thrown>,
    pub stirred: Rect,
    pub stirs: usize,
    count: usize,
    /// When it began: what the library moves goes by the same clock.
    pub begun: Instant,
    pub facts: Facts,
    front: String,
    seen: bool,
    calls: Option<(f64, f64)>,
    awake: f64,
    /// How loud a voice is, 0 to 1.
    pub level: f32,
    /// Motion is reduced: nothing swings, things are there or not.
    pub still: bool,
    low_told: i32,
    saved: Option<i32>,
    /// Since when the cable is out (None: it is in, or nobody has looked yet).
    unplugged: Option<f64>,
    /// Nobody has looked since it started or the screen came on: what is found then is how things are, not news.
    anew: bool,
    /// What the system is to do, in its own words.
    pub out: Vec<String>,
    /// How light the app in front is where the edge lies, asked for when something comes; and once more when another app came
    /// in front of what stands there, as soon as that has drawn itself.
    pub ask_ground: bool,
    ground_at: Option<f64>,
    /// How often it was asked since another app came in front (`GROUNDS`).
    grounds: usize,
}

impl Edge {
    pub fn new(f: Rc<Typography>) -> Self {
        Edge {
            f,
            liquid: Liquid::default(),
            finds: Finds::default(),
            power: None,
            bare: false,
            arrange: Arrange::default(),
            wrote: None,
            loud: None,
            now: 0.0,
            card: None,
            old: Vec::new(),
            until: None,
            lasting: Vec::new(),
            second: None,
            chosen: None,
            see: See::default(),
            thumb: Thumb::default(),
            at_thumb: false,
            beside: Beside::default(),
            loud_card: false,
            her: Her::default(),
            gathers: None,
            rests_at: None,
            isle_was: false,
            to_her: None,
            from_below: false,
            foot: false,
            chose: 0.0,
            talk: Default::default(),
            waiting: VecDeque::new(),
            shows: None,
            open: false,
            hers: None,
            reveals: None,
            all: Motion::at(0.0),
            panel: Panel::default(),
            tiles: Vec::new(),
            touch: Touch::default(),
            pressing: false,
            bright: Slider::new(THICK, panel::plan_of(false, &Default::default()).line().1, 0, 0.7),
            volume: Slider::new(THICK, panel::plan_of(false, &Default::default()).line().1, STEPS, 0.4),
            silent: (Motion::at(0.0), false),
            key: None,
            warm: Slider::new(CARD, panel::plan_of(false, &Default::default()).w, 0, 0.5),
            hold: None,
            warm_until: None,
            late: None,
            blooms: None,
            grows: false,
            sent: [-1; 3],
            asked: VecDeque::new(),
            lifts: None,
            volume_max: 15,
            finger: None,
            track: Tracker::default(),
            under: panel::under(false),
            thrown: None,
            stirred: NOTHING,
            stirs: 0,
            count: 0,
            begun: Instant::now(),
            facts: Facts::default(),
            front: String::new(),
            seen: true,
            calls: None,
            awake: 0.0,
            level: 0.0,
            still: false,
            low_told: 101,
            saved: None,
            unplugged: None,
            anew: true,
            out: Vec::new(),
            ask_ground: false,
            ground_at: None,
            grounds: 0,
        }
    }

    fn sys(&mut self, line: impl Into<String>) {
        self.out.push(line.into());
    }
    fn tell(&mut self, key: &str, what: &str) {
        if !key.is_empty() && !key.starts_with('.') {
            self.sys(format!("top tell {key} {what}"));
        }
    }
    fn touch_signal(&mut self, kind: &str) {
        self.sys(format!("haptic {kind}"));
    }

    /// How a key stands under its finger.
    pub fn touch_of(&self, h: Hit) -> Pressed {
        self.touch.of(&h)
    }
    pub fn pressed(&self) -> Vec<Hit> {
        self.touch.alive().copied().collect()
    }
    /// What Violet does, for her ring.
    pub fn she_does(&self) -> Mode {
        panel::she_does(self.lasting.iter().map(|l| &l.say))
    }

    // ---------------------------------------------------------------- what happens

    /// Something comes in at `now`. While nothing moves no step is taken, so the last one may be minutes old: what begins now would count
    /// from then, and be over before anybody saw it.
    pub fn wakes(&mut self, now: f64) {
        self.now = now;
        // (what goes under the edge, taken.rs, asks the library what time it is)
        violet::frame::stands_at(Some(self.begun + Duration::from_secs_f64(now.max(0.0))));
    }

    pub fn news(&mut self, line: &str) {
        let (what, rest) = line.split_once(' ').unwrap_or((line, ""));
        match what {
            "say" => {
                let (key, words) = rest.split_once(' ').unwrap_or((rest, ""));
                let say = Say::read(words).or_else(|| played(words).filter(|_| key == "music"));
                // (an application that is not the phone's own: under its own name, and no more than it may)
                let say = match key.strip_prefix("live:") {
                    Some(path) => say.and_then(|s| s.tamed(path)),
                    None => say,
                };
                match say {
                    Some(s) => self.say(key, s),
                    None => self.hush(key),
                }
            }
            // whoever said it is gone: only a timer runs on without them
            "bye" => {
                if !self.lasting.iter().any(|l| l.key == rest && matches!(l.say.what, What::Timer { .. })) {
                    self.hush(rest);
                }
            }
            "note" => self.note(rest),
            // (`V MAX`, `V MAX key up|down MS`, `V MAX key`: runtime/open/toplayer.rs `Volume`)
            "volume" => {
                let w: Vec<&str> = rest.split(' ').collect();
                let n = |i: usize| w.get(i).and_then(|w| w.parse::<i32>().ok());
                if let (Some(v), Some(max)) = (n(0), n(1)) {
                    let down = match w.get(3) {
                        Some(&"up") => Some(1.0),
                        Some(&"down") => Some(-1.0),
                        _ => None,
                    };
                    let key = (w.get(2) == Some(&"key")).then(|| down.map(|way| (way, n(4).unwrap_or(0) as f32 / 1000.0)));
                    self.loud(v, max.max(1), key);
                }
            }
            "screen" => self.screen(rest == "on"),
            // (the side key is held, and she comes to the thumb instead of over all of the glass)
            "thumb" => self.calls_thumb(),
            "foot" => {
                self.foot = rest == "1";
                if !self.foot {
                    self.finds.home_has_it();
                }
            }
            // (light has turned into dark under it, or dark into light)
            "ground" => self.ask_ground = true,
            "front" => {
                if rest != VIOLET {
                    self.thumb.goes(self.still);
                    // (what she says goes on over whatever is opened)
                    if self.liquid.isle.is() && self.to_her.is_none() && !self.liquid.isle.is_speech() {
                        self.liquid.isle.goes(false, 0.0, self.still);
                    }
                }
                if self.front == HOME && rest != HOME {
                    // (somebody went on: it does not come later, when nobody expects it)
                    self.showed();
                    self.shows = None;
                }
                self.front = rest.into();
                (self.ground_at, self.grounds) = (Some(self.now + GROUNDS[0]), 1);
                let front = self.front.clone();
                // its own page says it now
                self.drops(|t| !t.app.is_empty() && t.app == front);
                self.waiting.retain(|(k, _)| note_app(k) != front);
                let hers = self.card.as_ref().is_some_and(|c| !front.is_empty() && note_app(&c.key) == front);
                // (a word it says itself goes, and one that stood back for the page before comes)
                if hers || self.card.as_ref().map_or(self.goes_on().next().is_some(), |c| c.stands.small()) {
                    self.next();
                }
            }
            _ => {}
        }
    }

    fn say(&mut self, key: &str, mut s: Say) {
        if key == "copied" && s.sign.is_empty() {
            s.sign = "copy".into();
        }
        self.talk_said(&s);
        let lasts = match &s.what {
            What::Note { share, .. } => share.is_some(),
            _ => true,
        };
        if matches!(s.what, What::Timer { .. }) {
            self.calls = None;
            self.lasting.retain(|l| l.key != key);
            // (set anew, it is a new one)
            if self.card.as_ref().is_some_and(|c| c.key == key) {
                self.until = Some(self.now);
            }
        }
        if !lasts {
            // a message: it comes out, and is kept for later when there is something to do with it
            self.lasting.retain(|l| l.key != key);
            // (an app that is there now, and its flower stands there: that is whole first)
            if s.sign.starts_with("app:") && self.builds().is_some() {
                self.blooms.get_or_insert((self.now, None));
            }
            let stands = Stands::Said(s.clone());
            if let Some(w) = self.waiting.iter_mut().find(|w| w.0 == key) {
                w.1 = stands;
            } else if let Some(c) = self.card.as_mut().filter(|c| c.key == key && !c.stands.small()) {
                if c.stands != stands {
                    self.show(key, stands);
                }
            } else {
                self.waiting.push_back((key.into(), stands));
            }
            return self.next_if_free();
        }
        if let Some((x, y)) = s.taps {
            self.see.taps(key, x as f32, y as f32, self.now);
        }
        if let (What::Word { with, .. }, true) = (&s.what, s.open == VIOLET) {
            self.see.goes_on(self.now);
            match with {
                With::Eye => self.see.looks(self.now),
                // (begun at her button the page has just been darker under the four: that is said)
                With::Voice => self.see.hears(self.front != VIOLET && !self.talk.here, self.now),
                _ => {}
            }
        }
        // (what is built is said beside the camera, and opens from there: it was a card that came down first, "like a block")
        let word = matches!(s.what, What::Word { .. } | What::Try { .. }) || card::builds(&s.sign);
        // (the control center comes first, and then the word of it at the edge: both are the same black)
        let shows = match (&s.what, s.sign.as_str()) {
            (What::Try { .. }, "pill") => Some(Shows::Keys),
            (What::Try { .. }, "thumb" | "gesture") => Some(Shows::Her),
            // (what stands at the side one sees while she listens, and not before: it is asked when somebody touches its name)
            // (nor her word, nor the lines of a talk, nor what an app that she makes looks like)
            (What::Try { .. }, "edge" | "round" | "letters" | "dots" | "sprout") => None,
            (What::Try { .. }, _) => Some(Shows::Asks(SEES)),
            _ => None,
        };
        if matches!(s.what, What::Try { .. }) && s.sign == "motion" && self.lasting.iter().all(|l| l.key != key) {
            self.see.shows(self.now);
        }
        let first = shows == Some(Shows::Keys);
        let until = done(&s).map(|stays| self.now + stays);
        let known = self.lasting.iter().position(|l| l.key == key);
        let same = match known {
            Some(i) => {
                let l = &mut self.lasting[i];
                // the same question, or the same work a little further on, does not come out again
                let again = match (&l.say.what, &s.what) {
                    (What::Ask { title: a, .. }, What::Ask { title: b, .. }) | (What::Note { title: a, .. }, What::Note { title: b, .. }) | (What::Try { title: a, .. }, What::Try { title: b, .. }) => a != b,
                    // (another song while something else is in front)
                    (What::Music { title: a, .. }, What::Music { title: b, playing: true, .. }) => a != b && self.front != s.open,
                    _ => false,
                };
                // (what plays stands there small, as long as it plays; pushed away, it comes with the next song or when it is played again)
                if let (What::Music { playing: was, .. }, What::Music { playing, .. }) = (&l.say.what, &s.what) {
                    if was != playing {
                        l.away = !playing;
                    }
                }
                l.out &= !change_shows(&Stands::Said(l.say.clone()), &Stands::Said(s.clone()));
                l.say = s.clone();
                l.until = until;
                if again {
                    (l.small, l.away) = (word, first);
                }
                !again
            }
            None => {
                // (an app's live session stands there small as long as it goes on, as music does)
                let (music, silent) = (matches!(s.what, What::Music { .. } | What::Call { .. }), matches!(s.what, What::Music { playing: false, .. }));
                self.lasting.push(Lasting { key: key.into(), say: s.clone(), small: word || music, away: silent || first, until, out: false });
                false
            }
        };
        if let Some(what) = shows.filter(|_| !same) {
            self.shows = Some((what, None));
        }
        if until.is_none() {
            self.tile_of(key, &s);
        }
        if self.lasting.iter().any(|l| l.key == key && l.away) && self.card.as_ref().is_some_and(|c| c.key == key && c.stands.small()) {
            return self.next();
        }
        if self.card.as_ref().is_some_and(|c| c.key == key) {
            let small = self.card.as_ref().is_some_and(|c| c.stands.small());
            let stands = if small { Stands::Small(s) } else { Stands::Said(s) };
            if same || small == word {
                if let Some(c) = self.card.as_mut() {
                    if change_shows(&c.stands, &stands) {
                        // another word: the old one goes, the new one comes, in the same black
                        return self.show(key, stands);
                    }
                    c.stands = stands;
                    self.panel.stale = true;
                }
                if self.liquid.isle.is() {
                    self.isle_says();
                }
                // (said once more it has its time once more)
                if until.is_some() {
                    self.until = until;
                }
                self.fits();
                return;
            }
        }
        self.next_if_free();
    }

    fn hush(&mut self, key: &str) {
        // (a timer that is taken back lets the phone sleep again, and is quiet)
        if key == "timer" && self.lasting.iter().any(|l| l.key == key) {
            self.sys("wakelock 0");
            self.awake = 0.0;
            if self.calls.take().is_some() {
                self.sys("sound stop");
            }
        }
        if self.lasting.iter().any(|l| l.key == key && matches!(l.say.what, What::Try { .. })) {
            self.shows = None;
        }
        self.lasting.retain(|l| l.key != key);
        if !self.lasting.iter().any(|l| l.say.open == VIOLET && matches!(l.say.what, What::Word { .. })) {
            self.see.stops(self.now);
        }
        self.waiting.retain(|w| w.0 != key);
        self.drop_tile(key);
        if self.card.as_ref().is_some_and(|c| c.key == key) {
            // (nearly there, and it goes on no more: it is done, whoever says so first)
            if self.builds().is_some_and(|share| share >= 0.95) {
                self.blooms.get_or_insert((self.now, None));
            }
            if self.liquid.isle.is() && self.blooms.is_none() {
                self.liquid.isle.goes(false, 0.0, self.still);
            }
            self.next();
        } else {
            self.part();
        }
    }
    /// The app is built: what grew of it at the edge hurries to its end.
    pub fn hurries(&self) -> bool {
        self.blooms.is_some()
    }
    /// An app is being built, and its flower stands at the edge: how far that is.
    fn builds(&self) -> Option<f32> {
        let c = self.card.as_ref().filter(|_| !self.still && !self.open)?;
        matches!(&c.stands, Stands::Said(s) | Stands::Small(s) if s.sign == "made").then(|| c.stands.share()).flatten()
    }
    /// What grows at the edge is another picture with every one of the panel's.
    pub fn grows(&self) -> bool {
        self.grows || self.blooms.is_some()
    }

    /// An application notified: `PATH front|behind[,installed] TITLE\tTEXT`.
    fn note(&mut self, rest: &str) {
        let mut w = rest.splitn(3, ' ');
        let (Some(path), Some(how), Some(words)) = (w.next(), w.next(), w.next()) else { return };
        if how.starts_with("front") {
            return;
        }
        let (title, text) = words.split_once('\t').unwrap_or((words, ""));
        let name = path.rsplit('/').next().unwrap_or("");
        let mut say = Say::note(title.trim(), text.trim()).sign(&format!("app:{name}")).opens(path);
        // who wrote stands where the application's name would; only the phone's own applications may say who, and nobody
        // is called as the phone is
        if !how.ends_with("installed") {
            if let Some((who, what)) = text.split_once(": ").filter(|(w, t)| (1..=24).contains(&w.chars().count()) && !t.trim().is_empty() && !w.contains('.') && !w.to_lowercase().contains("violet")) {
                say = Say::note(who.trim(), what.trim()).sign(&format!("face:{}", who.trim())).opens(path);
            }
        }
        let key = format!(".note {path} {}", self.panel.count());
        self.keep(&key, Stands::Said(say.clone()), path);
        self.waiting.push_back((key, Stands::Said(say)));
        self.touch_signal("tick");
        self.next_if_free();
    }

    /// The volume is another one: by its keys it comes out, changed anywhere else it is only known. `key`: one of the phone's own keys did it, and if one is down now, which way it goes and for how long it has been (s).
    fn loud(&mut self, v: i32, max: i32, key: Option<Option<(f32, f32)>>) {
        self.volume_max = max;
        let share = v as f32 / max as f32;
        let Some(down) = key else {
            // (what a finger set here comes back as news, each value by itself, and the last ones when it is gone: it is no news here, and the line does not go back to it. It went from step to step after the finger once more)
            let asked = self.asked.iter().position(|a| a.0 == v).filter(|_| self.asked.back().is_some_and(|last| self.now - last.1 < ASKED));
            if let Some(n) = asked {
                self.asked.drain(..=n);
                return;
            }
            self.asked.clear();
            self.sent[1] = -1;
            self.volume.set(share);
            return;
        };
        self.sent[1] = -1;
        self.asked.clear();
        self.short_one_lifts();
        let was = std::mem::replace(&mut self.key, down.map(|(way, _)| (way, self.now)));
        let there = self.shows_volume();
        // a finger has it: what a key does is only known
        if self.volume.held() {
            return;
        }
        match (was, down) {
            // (it goes on as long as it is down; and where it is let go of the line comes to rest)
            (Some((way, _)), Some((is, since))) if way == is => return self.volume.key_runs(share, since),
            (Some(_), None) => self.volume.key_up(share),
            _ => {
                let more = share - self.volume.level();
                let stuck = more.abs() < 0.001 && (share >= 1.0 || share <= 0.0);
                // (pressed so shortly that nobody saw it down, it says so itself: by what it did, or at which end it stands)
                let (way, since) = down.unwrap_or((if more > 0.001 || stuck && share >= 1.0 { 1.0 } else { -1.0 }, 0.0));
                // each press of a key is felt, and nothing while it runs; at its end that is all there is
                self.touch_signal(if stuck { "press" } else { "tick" });
                self.volume.key_down(way, share, since);
                if down.is_none() {
                    self.lifts = Some(self.now + SHORT);
                }
                if !there && !self.open && self.finger.is_none() {
                    if self.loud_card {
                        self.show(".volume", Stands::Volume);
                    } else {
                        self.ask_ground |= self.card.is_none();
                        self.beside.come(self.still);
                    }
                }
            }
        }
        // (as long as a key is down it stays)
        self.volume_stays();
    }
    /// The volume is seen, in its card or at the side. (In the control center it always is.)
    fn shows_volume(&self) -> bool {
        self.beside.there() || self.card.as_ref().is_some_and(|c| c.stands == Stands::Volume)
    }
    /// It goes a moment from now; but as long as a key is down, or a finger on it, it stays.
    fn volume_stays(&mut self) {
        let until = (self.key.is_none() && !self.volume.held()).then_some(self.now + VOLUME_STAYS);
        if self.beside.there() {
            self.beside.until = until;
        } else if self.shows_volume() {
            self.until = until;
        }
    }

    /// The screen went off, a lock or a question of the system's lies over all: nothing is said to nobody.
    fn screen(&mut self, on: bool) {
        if on == self.seen {
            return;
        }
        self.seen = on;
        if !on { self.talk.phone.finish(true); }
        self.old.clear();
        if on {
            self.anew = true;
            self.next();
            // it stands there already when the screen comes on
            if let Some(c) = &mut self.card {
                c.here.set(1.0);
                c.wait = 0.0;
                let s = card::shape(&c.stands, &self.f);
                self.liquid.set(s);
            }
            return;
        }
        self.finger = None;
        self.lets_go_of_key();
        self.see.end();
        self.blooms = None;
        self.beside.go(true);
        self.her = Her::default();
        (self.gathers, self.rests_at, self.to_her) = (None, None, None);
        self.showed();
        self.shows = None;
        self.thumb.gone();
        self.open = false;
        self.all.set(0.0);
        if let Some(c) = self.card.take() {
            self.keep_if_useful(&c.key, &c.stands);
        }
        self.until = None;
        let night = self.liquid.night;
        self.liquid = Liquid::default();
        self.liquid.night = night;
        (self.hers, self.reveals, self.power) = (None, None, None);
        if self.arrange.is() {
            // (what was changed by then is kept)
            let plan = self.plan();
            self.arrange.drops(&plan, [0.0; 2]);
            self.arrange.drops_handle(&plan, 0.0, false, true);
            self.keeps_arranged();
            self.arrange.rests(&plan);
        }
        self.panel.cool();
        self.keep_waiting();
    }

    fn short_one_lifts(&mut self) {
        if self.lifts.take().is_some() {
            let level = self.volume.level();
            self.volume.key_up(level);
        }
    }
    /// No key of the volume is down any more, whatever was heard of it.
    fn lets_go_of_key(&mut self) {
        self.short_one_lifts();
        if self.key.take().is_some() {
            let level = self.volume.level();
            self.volume.key_up(level);
            self.volume_stays();
        }
    }

    /// A message that had its time lies below when there is something to do with it.
    fn keep_if_useful(&mut self, key: &str, stands: &Stands) {
        let Stands::Said(s) = stands else { return };
        let useful = matches!(&s.what, What::Note { key, .. } if !key.is_empty()) || !s.open.is_empty();
        if useful && !key.starts_with('.') && !self.lasting.iter().any(|l| l.key == key) {
            self.keep(key, stands.clone(), "");
        }
    }

    /// Messages nobody saw are not lost: they lie in what is pulled down.
    fn keep_waiting(&mut self) {
        for (key, stands) in std::mem::take(&mut self.waiting) {
            if !key.starts_with('.') {
                self.keep(&key, stands, "");
            }
        }
    }

    pub fn told(&mut self, f: Facts) {
        let was = std::mem::replace(&mut self.facts, f);
        let f = &self.facts;
        // (what the charger does is one thing after the other, on the phone in one minute: only the cable counts)
        let plugged = f.plugged;
        let out_for = self.unplugged.map_or(0.0, |t| self.now - t);
        // (25 December, the owner: "I don't want that charging feedback unless I have just newly plugged in my phone")
        let anew = std::mem::take(&mut self.anew);
        self.unplugged = match (plugged, anew) {
            (true, _) => None,
            (false, true) => Some(self.now - UNPLUGGED),
            _ => self.unplugged.or(Some(self.now)),
        };
        let level = f.battery;
        // (what was only just written down may be asked for before it was)
        self.wrote = self.wrote.filter(|at| self.now - at < 3.0 && was.controls != f.controls);
        if self.wrote.is_none() && !self.open && self.arrange.kept(&f.controls) {
            self.panel.stale = true;
        }
        if !self.bright.moving() && was.bright != f.bright {
            self.bright.set(f.bright as f32 / 100.0);
        }
        if !self.warm.held() && was.warm != f.warm {
            self.warm.set(f.warm as f32 / 100.0);
        }
        if !self.volume.held() && !self.open && was.volume != f.volume && f.volume.1 > 0 && !self.beside.there() && self.card.as_ref().is_none_or(|c| c.stands != Stands::Volume) {
            self.volume_max = f.volume.1;
            self.volume.put(f.volume.0 as f32 / f.volume.1 as f32);
        }
        if !anew && plugged && out_for >= UNPLUGGED && level >= 0 {
            self.low_told = 101;
            self.waiting.retain(|w| !matches!(w.1, Stands::Low { .. }));
            if matches!(self.card.as_ref().map(|c| &c.stands), Some(Stands::Low { .. })) {
                self.next();
            }
            if let Some(b) = self.saved.take() {
                self.sys(format!("brightness {b}"));
                self.bright.set(b as f32 / 100.0);
            }
            self.waiting.push_back((".charge".into(), Stands::Plugged { level }));
            self.next_if_free();
        } else if self.facts.known && !plugged && (0..=15).contains(&level) {
            let step = if level <= 5 { 5 } else { 15 };
            if step < self.low_told {
                self.low_told = step;
                let line = self.facts.left_line.clone();
                self.waiting.push_back((".low".into(), Stands::Low { level, line, key: self.saved.is_none() && self.facts.bright > DIM }));
                self.next_if_free();
            }
        }
        if was != self.facts {
            self.panel.stale = true;
            if let Some(Card { stands: Stands::Plugged { level }, .. }) = &mut self.card {
                *level = self.facts.battery;
            }
        }
    }

    // ---------------------------------------------------------------- what stands there

    fn show(&mut self, key: &str, stands: Stands) {
        // (from one word to another)
        let words = stands.small() && self.card.as_ref().is_some_and(|c| c.stands.small()) && !self.still;
        if let Some(since) = self.card.as_ref().filter(|c| words && c.stands != stands && self.now - c.since < GATHERS && c.kept.is_none() && self.lasting.iter().any(|l| l.key == key)).map(|c| c.since) {
            self.gathers = Some(since + GATHERS);
            return;
        }
        self.gathers = None;
        let shines = self.card.as_ref().filter(|c| words && card::her(&c.stands, &self.f, false).is_some()).map_or(self.now, |c| c.shines);
        if self.card.is_none() && self.old.iter().all(|c| c.here.value < 0.3) {
            self.ask_ground = true;
        }
        let first = self.card.is_none();
        self.leave();
        if let Some(c) = self.old.last_mut().filter(|_| words) {
            c.turns = true;
        }
        let stay = stands.stays();
        self.until = stay.map(|s| self.now + s);
        self.panel.stale = true;
        // (what she makes goes on where it was, in a message, in the word it becomes and in its tile)
        let grown = self.grown_so_far(key, &stands);
        self.card = Some(Card { key: key.into(), stands, here: Motion::at(0.0), wait: if first { 0.09 } else if words { NEXT_AFTER } else { 0.05 }, turns: words, since: self.now, grown, kept: None, shines });
        self.part();
        let shape = self.size_of(&self.card.as_ref().map_or(Stands::Volume, |c| c.stands.clone()));
        if self.still {
            self.liquid.set(shape);
            self.beside();
            return;
        }
        // a large thing out of the small drop: the drop is wide enough at once to be its neck
        if self.liquid.h.value < 40.0 && shape.h > 60.0 {
            let l = &mut self.liquid;
            for (m, least) in [(&mut l.w, 22.0f32), (&mut l.r, 44.0), (&mut l.k, 34.0)] {
                if m.value < least {
                    let v = m.velocity;
                    m.set(least);
                    m.velocity = v;
                }
            }
        }
        if !first && !words && (self.liquid.h.target - shape.h).abs() < 1.0 {
            self.liquid.kick(150.0);
        }
        self.liquid.to(shape, words.then_some(her::GOES));
        if let Some(c) = self.card.as_mut().filter(|c| c.stands == Stands::Volume) {
            c.wait = 0.05;
            self.liquid.quickly();
        }
        self.beside();
    }

    /// What stands there says something longer or shorter now: the black goes with it.
    fn fits(&mut self) {
        self.part();
        let Some(c) = &self.card else { return };
        let shape = self.size_of(&c.stands);
        if (self.liquid.w.target - shape.w).abs() > 0.6 || (self.liquid.h.target - shape.h).abs() > 0.6 || (self.liquid.x.target - shape.x).abs() > 0.6 {
            let by = if c.stands.small() { her::GOES } else { BACK_SOFT };
            if self.still { self.liquid.set(shape) } else { self.liquid.to(shape, Some(by)) }
        }
        self.beside();
    }
    /// What goes on and is to be seen, the newest last. Not what the page in front says itself: "Listening" stood at the top of the page
    /// one talks to, over its ring. (A question is asked everywhere, and a timer is nobody's page.)
    fn goes_on(&self) -> impl DoubleEndedIterator<Item = &Lasting> {
        // (she is on her way already: her page is the one in front from then on)
        let front = if self.hers.is_some() { VIOLET } else { &self.front };
        let own = move |s: &Say| !front.is_empty() && s.open == front && !matches!(s.what, What::Ask { .. } | What::Timer { .. });
        self.lasting.iter().filter(move |l| !l.away && !own(&l.say) && l.until.is_none_or(|t| self.now < t))
    }
    /// Two things at once: the newer one has the bead, the older one hangs beside it as a drop.
    fn part(&mut self) {
        let front = self.card.as_ref().filter(|c| c.stands.small() && self.lasting.iter().any(|l| l.key == c.key)).map(|c| c.key.clone());
        // (what is tried has no sign: it stands back altogether, and is among what one pulls down)
        let more = |l: &&Lasting| Some(&l.key) != front.as_ref() && !matches!(l.say.what, What::Ask { .. } | What::Try { .. });
        self.second = front.as_ref().and_then(|_| self.goes_on().rev().find(more).map(|l| (l.key.clone(), l.say.clone())));
    }
    /// How large what stands there is, with what stands beside it.
    fn size_of(&self, stands: &Stands) -> Shape {
        match (stands, &self.second) {
            (Stands::Small(a) | Stands::Said(a), Some(_)) if stands.small() => card::shape_of_two(&self.f, a).0,
            _ => card::shape(stands, &self.f),
        }
    }
    /// The drop of what else goes on hangs beside what stands there now, or goes back into it.
    fn beside(&mut self) {
        let at = match (self.card.as_ref().map(|c| &c.stands), &self.second) {
            (Some(Stands::Small(a) | Stands::Said(a)), Some(_)) => Some(card::shape_of_two(&self.f, a).1),
            _ => None,
        };
        self.liquid.beside(at, self.still);
    }

    /// How far what `key` makes is seen to be by now; a new one begins.
    fn grown_so_far(&self, key: &str, stands: &Stands) -> Growing {
        let was = self.card.iter().chain(&self.old).filter(|c| c.key == key).map(|c| c.grown).chain(self.tiles.iter().filter(|t| t.key == key).map(|t| t.grown));
        match stands.share() {
            Some(share) => was.filter(|g| g.is() <= share + 0.05).fold(Growing::begins(), |a, b| if b.is() > a.is() { b } else { a }),
            None => Growing::at(1.0),
        }
    }

    /// What stands there goes, on its own.
    fn leave(&mut self) {
        if let Some(mut c) = self.card.take() {
            c.here.aim(0.0);
            c.turns = false;
            if c.here.value > 0.02 && !self.still {
                self.old.push(c);
            }
            if self.old.len() > 2 {
                self.old.remove(0);
            }
        }
        self.until = None;
    }

    fn rest(&mut self) {
        self.leave();
        self.part();
        if self.still {
            self.liquid.set(liquid::REST);
        } else {
            self.liquid.to(liquid::REST, Some(HIDE));
            self.liquid.slow_corner();
        }
        self.beside();
    }

    fn next_if_free(&mut self) {
        let passing = self.card.as_ref().is_some_and(|c| !c.stands.small() && !matches!(c.stands, Stands::Said(Say { what: What::Ask { .. }, .. })));
        if !passing {
            self.next();
        } else if let Some(u) = self.until {
            // others wait: this one has its shortest time
            let since = self.card.as_ref().map_or(self.now, |c| c.since);
            self.until = Some(u.min(since + STAYS * 0.55).max(self.now + 0.1));
        }
    }

    /// The most urgent of what is there to be said.
    fn next(&mut self) {
        let now = self.now;
        self.lasting.retain(|l| l.until.is_none_or(|t| now < t));
        // (while the island is opened it is about what it is about; what comes meanwhile is said once it is a word again)
        if self.open || !self.seen || self.blooms.is_some() || self.liquid.isle.is() || self.finger.as_ref().is_some_and(|f| f.moved && f.on == On::Edge) {
            return;
        }
        if let Some((key, stands)) = self.waiting.pop_front() {
            // (nothing goes back into the black any more: a message that came as a word of hers was taken back stood there for a tenth of a second, and was gone)
            self.rests_at = None;
            return self.show(&key, stands);
        }
        // a question, then the message of something that has just begun, then the word of what goes on: the newest
        let ask = self.goes_on().find(|l| matches!(l.say.what, What::Ask { .. }));
        let begun = self.goes_on().rev().find(|l| !l.small);
        let chosen = self.chosen.as_ref().and_then(|k| self.goes_on().find(|l| l.key == *k));
        let still_chosen = chosen.map(|l| l.key.clone());
        let word = chosen.or(self.goes_on().rev().min_by_key(|l| match l.say.what {
            What::Word { .. } => 0,
            What::Timer { .. } | What::Try { .. } => 1,
            _ => 2,
        }));
        let next = match (ask.or(begun), word) {
            (Some(l), _) => Some((l.key.clone(), Stands::Said(l.say.clone()))),
            (None, Some(l)) => Some((l.key.clone(), Stands::Small(l.say.clone()))),
            (None, None) => None,
        };
        self.chosen = still_chosen;
        let Some((key, stands)) = next else {
            // (a word goes a moment after it was taken back: the next one may be on its way, and then nothing closes and opens again)
            if self.card.as_ref().is_some_and(|c| c.stands.small() && c.kept.is_none() && card::her(&c.stands, &self.f, false).is_some()) && !self.still {
                match self.rests_at {
                    None => return self.rests_at = Some(self.now + BETWEEN),
                    Some(t) if self.now < t => return,
                    _ => {}
                }
            }
            self.rests_at = None;
            return self.rest();
        };
        self.rests_at = None;
        if self.card.as_ref().is_some_and(|c| c.key == key && c.stands == stands) {
            return self.fits();
        }
        self.show(&key, stands);
    }

    /// Its time is over, or it was pushed up.
    fn over(&mut self, pushed: bool) {
        let Some(c) = &self.card else { return };
        let (key, stands) = (c.key.clone(), c.stands.clone());
        // (she does not hear on without a sign)
        if pushed && stands.talk() {
            return self.ends_talk();
        }
        if matches!(&stands, Stands::Said(s) | Stands::Small(s) if done(s).is_some()) {
            self.lasting.retain(|l| l.key != key);
        } else if let Some(l) = self.lasting.iter_mut().find(|l| l.key == key) {
            match l.say.what {
                What::Ask { .. } => l.away = pushed,
                // (not answered it is its name again)
                What::Try { .. } => (l.small, l.away) = (true, pushed),
                What::Word { .. } => l.away = pushed,
                // what goes on stays on as a word; pushed up as a word it is away
                _ if stands.small() => l.away = pushed,
                What::Note { ref then, .. } => (l.small, l.away) = (true, then.is_empty()),
                What::Music { playing, .. } => (l.small, l.away) = (true, !playing),
                What::Call { .. } => (l.small, l.away) = (true, pushed),
                _ => l.small = true,
            }
        } else {
            self.keep_if_useful(&key, &stands);
        }
        if pushed {
            self.tell(&key, "away");
            if key == "timer" && self.calls.is_some() {
                return self.end_timer();
            }
        }
        self.until = None;
        self.next();
    }

    /// To Violet's own page, by a touch on what it says of itself or a pull on it: it flows open. The black runs from there over all of the
    /// glass, the word and the ring beside it go out in it, and her page, which opened under it, comes out of it. (25 December, the owner: "when
    /// clicking at the top on listening or thinking, it doesn't smoothly, liquidly open, it is instant and bad".) `speed`: the finger's.
    fn to_violet(&mut self, speed: f32) {
        if let Some(f) = &mut self.finger {
            f.gone = true;
        }
        self.touch_signal("press");
        // (which word it was: Violet goes to what it is about)
        let card = self.card.as_ref().map(|c| (c.key.clone(), c.stands.clone()));
        if let Some((key, _)) = &card {
            self.tell(key, "tap");
        }
        self.sys(format!("open {VIOLET}"));
        let Some((_, stands)) = card.filter(|_| self.front != VIOLET && !self.still) else {
            self.liquid.cloth.goes(Stop::Up, 0.0, self.still);
            return;
        };
        if !self.liquid.cloth.poured() {
            self.liquid.cloth.pours(card::ring_in(&stands, &self.f));
        }
        self.leave();
        self.open = true;
        self.all.set(0.0);
        self.liquid.cloth.goes(Stop::Hers, speed, false);
        self.hers = Some(self.now);
    }

    fn end_timer(&mut self) {
        self.tell("timer", "end");
        self.hush("timer");
    }

    // ---------------------------------------------------------------- what is pulled down

    fn keep(&mut self, key: &str, stands: Stands, app: &str) {
        self.drop_tile(key);
        let grown = self.grown_so_far(key, &stands);
        let mut comes = Motion::at(1.0);
        if self.open && !self.still {
            comes.set(0.0);
            comes.aim(1.0);
        }
        self.count += 1;
        self.tiles.insert(0, Tile { key: key.into(), stands, at: self.facts.time.clone(), app: app.into(), id: self.count, y: Motion::at(0.0), comes, fresh: true, grown, kept: None });
        if let Some(t) = &mut self.thrown {
            t.at += 1;
        }
        while self.tiles.len() > KEPT {
            let Some(last) = self.tiles.pop() else { break };
            self.under.iter_mut().for_each(|u| u.drops(last.id));
        }
        self.places();
    }
    /// What goes on has a tile there for as long as it does; a word has one only when it leads somewhere.
    fn tile_of(&mut self, key: &str, s: &Say) {
        if matches!(s.what, What::Word { with: With::Check | With::Nothing, .. }) || self.lasting.iter().any(|l| l.key == key && l.out) {
            return;
        }
        if let Some(t) = self.tiles.iter_mut().find(|t| t.key == key) {
            // (other work: that begins)
            if !matches!((&t.stands, &s.what), (Stands::Said(Say { what: What::Note { title: a, .. }, .. }), What::Note { title: b, .. }) if a == b) {
                t.grown = Growing::begins();
            }
            t.stands = Stands::Said(s.clone());
            self.panel.stale = true;
            return;
        }
        self.keep(key, Stands::Said(s.clone()), "");
    }
    /// What is tried stays, said among what is pulled down: its tile says so for a second, and goes.
    fn keeps_there(&mut self, key: &str) {
        self.touch_signal("commit");
        self.tell(key, "yes");
        self.shows = None;
        self.lasting.retain(|l| l.key != key);
        let now = self.now;
        if let Some(t) = self.tiles.iter_mut().find(|t| t.key == key) {
            // (Home takes back what it said of it: that is this one no more)
            (t.key, t.kept) = (".kept".into(), Some(now));
        }
        self.panel.stale = true;
    }
    fn drop_tile(&mut self, key: &str) {
        self.drops(|t| t.key == key);
    }
    /// Whoever said it takes it back, or says it itself now.
    fn drops(&mut self, gone: impl Fn(&Tile) -> bool) {
        // (and what the edge keeps of it is nothing to have back any more)
        if self.thrown.take_if(|t| gone(&t.tile)).is_some() {
            self.under.iter_mut().for_each(Taken::forgets);
            self.places();
        }
        let mut n = 0;
        while let Some(i) = self.tiles.iter().position(&gone) {
            let id = self.tiles.remove(i).id;
            self.under.iter_mut().for_each(|u| u.drops(id));
            if let Some(t) = self.thrown.as_mut().filter(|t| t.at > i) {
                t.at -= 1;
            }
            n += 1;
        }
        if n > 0 {
            self.places();
        }
    }
    /// Each tile goes to its place; all of it is as long as they make it.
    fn places(&mut self) {
        self.panel.stale = true;
        let open = self.open;
        for (i, t) in self.tiles.iter_mut().enumerate() {
            let y = i as f32 * panel::PITCH;
            if open && !std::mem::take(&mut t.fresh) {
                t.y.aim(y);
            } else {
                t.y.set(y);
            }
        }
        if let Some(t) = &mut self.thrown {
            t.y.aim((t.at as f32 - t.from as f32) * panel::PITCH);
        }
        if self.open {
            let base = self.full();
            self.liquid.cloth.fits(base, self.still);
        }
    }
    pub fn shown_tiles(&self) -> usize {
        self.tiles.len().min(self.plan().most)
    }
    /// How much of the room of a tile the others have by now: it goes under the edge, or comes back from there.
    fn room_closed(&self, id: usize) -> f32 {
        self.under.iter().map(|u| u.closed(id)).fold(0.0, f32::max)
    }
    /// What lies there: each tile, how far down it is by now from the first one's place, and whether it lies there itself (else it is under the edge, and only its room closes, or opens again).
    pub fn lying(&self) -> impl Iterator<Item = (&Tile, f32, bool)> + '_ {
        let mut up = 0.0;
        self.tiles.iter().map(move |t| {
            let (y, closed) = (t.y.value - up, self.room_closed(t.id));
            up += closed * panel::PITCH;
            (t, y, closed <= 0.0)
        })
    }
    /// How far down the keys and what lies under them reach: under that is only her ring, and the page. As the others close up over one that goes under the edge, that comes up with them. But what can be had back has its place
    /// there still, under the edge: as long as that keeps it there is room for it.
    pub fn full(&self) -> f32 {
        if self.arrange.on() {
            return self.arrange.base(&self.plan());
        }
        let (mut lie, mut own) = (self.tiles.len() as f32, self.thrown.as_ref().map_or(0, |t| t.at + 1));
        for (i, t) in self.tiles.iter().enumerate() {
            let closed = self.room_closed(t.id);
            lie -= closed;
            if closed > 0.0 && self.under.iter().any(|u| u.gives_back(t.id)) {
                own = own.max(i + 1);
            }
        }
        self.plan().base(lie.max(own as f32))
    }
    /// Where everything stands in it: it is the wide one, or the slim one.
    pub fn plan(&self) -> Plan {
        panel::plan_of(self.liquid.cloth.slim, &self.arrange.layout)
    }
    /// The same in what is as wide as the glass: the page of all there are.
    pub fn wide(&self) -> Plan {
        panel::plan_of(false, &self.arrange.layout)
    }
    /// A timer runs.
    pub fn times(&self) -> bool {
        self.lasting.iter().any(|l| matches!(l.say.what, What::Timer { .. }))
    }

    /// How much of her ring there may be in it.
    pub fn has_ring(&self) -> f32 {
        if self.bare { 0.0 } else { self.arrange.rest() }
    }
    /// What a pull brings, each thing in its place. (At rest too, so that it can be drawn before anybody pulls: main.rs `Pictures::ready`.)
    pub fn laid_out(&mut self) {
        self.panel.opened();
        self.bare = false;
        let plan = self.plan();
        self.arrange.rests(&plan);
        // (nothing lies under the edge yet)
        self.tiles.retain(|t| t.key != GONE);
        self.under = panel::under(self.liquid.cloth.slim);
        let (base, plan) = (self.full(), self.plan());
        // (in its own card the volume's line is shorter)
        for s in [&mut self.bright, &mut self.volume] {
            s.stands(THICK, plan.line().1);
        }
        self.warm.wide(plan.w);
        self.liquid.cloth.stands_on(base);
        self.places();
    }
    /// It may be drawn before it is pulled down: nothing of it is seen, its slider is not seen elsewhere, and what moves still moves by less
    /// than anybody sees. (The drop swings for a second when all of it has gone up: whoever pulls again does not wait for that. But a word that is coming out has every picture for itself: only how deep it is was asked for here,
    /// and that is all but still from its first moment on.)
    pub fn may_be_laid_out(&self) -> bool {
        let l = &self.liquid;
        let near = |m: &Motion, far: f32| (m.value - m.target).abs() < far;
        let still = if self.card.is_some() { [&l.x, &l.w, &l.h, &l.r, &l.k, &l.bow].into_iter().all(|m| near(m, 0.3)) } else { near(&l.h, 1.0) && near(&l.w, 1.0) };
        let still = still && !l.cloth.on() && self.old.is_empty() && self.card.as_ref().is_none_or(|c| c.wait <= 0.0 && near(&c.here, 0.01) && !self.check_comes(c)) && !self.thumb.moving() && !self.thumb.held() && !self.see.moving(self.now);
        self.seen && !self.open && self.finger.is_none() && still && !self.beside.is() && !self.liquid.isle.is() && !self.old.iter().chain(&self.card).any(|c| c.stands == Stands::Volume)
    }
    /// All of it is on its way: what stood at the edge goes, and what lies there has its place.
    fn comes(&mut self) {
        self.leave();
        // (its line is in there)
        self.beside.go(self.still);
        self.open = true;
        self.all.set(1.0);
        self.keep_waiting();
        self.laid_out();
        self.sys("look");
        self.touch_signal("tick");
        self.liquid.set(liquid::REST);
        self.liquid.beside(None, true);
    }

    #[cfg(test)]
    pub fn finger_is_down(&self) -> bool {
        self.finger.is_some()
    }
    pub fn close(&mut self) {
        self.close_at(0.0);
    }
    fn close_at(&mut self, speed: f32) {
        if !self.open {
            return;
        }
        self.liquid.cloth.goes(Stop::Up, speed, self.still);
        self.closed();
    }
    fn closed(&mut self) {
        self.open = false;
        (self.hold, self.warm_until, self.hers, self.reveals) = (None, None, None, None);
        // (as it stands: it goes up with all the rest)
        if self.arrange.on() {
            self.arrange.leaves_page();
            self.arrange.finger = None;
            let plan = self.plan();
            self.arrange.drops(&plan, [0.0; 2]);
            self.arrange.drops_handle(&plan, 0.0, false, true);
            self.keeps_arranged();
        }
        if let Some(p) = &mut self.power {
            p.leaves();
        }
        self.touch.up();
        self.panel.cool();
        // (what the edge keeps is gone for good now, and so is what is on its way there: it goes with all of it)
        self.under.iter_mut().for_each(Taken::close);
        self.for_good();
        for side in 0..2 {
            if let Some(id) = self.under[side].going() {
                self.over_with(side, id);
            }
        }
        self.liquid.set(liquid::REST);
        // (what goes on says so again once the edge is up)
        self.until = None;
        self.next();
        // (and the black it stands in is there already, under all this: it comes out from under it whole. It grew out of the camera while this went up, and what the one had left and the other had not reached yet was bare for some
        // pictures: "the right half ... glitches from not being there to being there", the owner, 28 December)
        let word = self.liquid.aims_at();
        if self.card.as_ref().is_some_and(|c| c.stands.small()) && [word.x - word.w, word.x + word.w].iter().all(|x| self.liquid.cloth.at(*x) > word.h + word.k) {
            self.liquid.set(word);
            // (the drop beside it as well, where there is black over all of that)
            if self.liquid.drop_aims_at().is_some_and(|(x, r)| self.liquid.cloth.at(x + r) > 2.0 * liquid::DROP + 4.0) {
                self.liquid.drop_is_there();
            }
        }
        // (what stood there goes with the edge, as it came. Only for a card that comes now, and stands where the keys were, it goes ahead of that)
        if self.card.as_ref().is_some_and(|c| !c.stands.small()) {
            self.all.aim(0.0);
        }
    }

    /// All of it is hers: the black goes on down over the glass, and her own page opens under it and listens. Without a Mac it is the page that finds one.
    fn hers(&mut self, speed: f32) {
        if self.hers.is_some() {
            return;
        }
        if let Some(f) = &mut self.finger {
            f.gone = true;
        }
        self.touch_signal("commit");
        self.sys(format!("set ui.agent {}", if self.facts.mac.is_some() { "talk" } else { "pair" }));
        self.sys(format!("open {VIOLET}"));
        self.liquid.cloth.goes(Stop::Hers, speed, self.still);
        self.hers = Some(self.now);
    }
    /// When her page is there under the black, the black is no longer needed.
    fn her_page_in(&self) -> Option<f64> {
        self.hers.filter(|_| self.reveals.is_none()).map(|since| since + if self.front == VIOLET { HER_PAGE_IN } else { HER_PAGE_LATEST })
    }
    /// How much of her page is seen through the black by now, 0 to 1. None: it is black, or not there.
    pub fn revealed(&self) -> Option<f32> {
        self.reveals.map(|since| smoothstep(0.0, 1.0, ((self.now - since) / REVEALS) as f32))
    }

    // ---------------------------------------------------------------- a finger

    pub fn touch(&mut self, e: &Event, f: &Typography) {
        let (x, y) = (e.x as f32 / 2.0, e.y as f32 / 2.0);
        if self.talk.phone.active() {
            if e.kind == TOUCH_UP {
                self.talk.phone.finish(e.code == 1);
                self.finger = None;
                self.touch.up();
                self.thumb.goes_back(self.still);
                self.close();
            }
            return;
        }
        if self.power.is_some() {
            return self.powers(e, x, y);
        }
        if self.arrange.on() && self.open {
            return self.arranging(e, x, y);
        }
        if self.thumb.on() && self.finger.is_none() {
            return self.thumbs(e, x, y);
        }
        // (pulled up from below: until she lets go of the glass, or is let go of)
        if self.thumb.held() {
            return self.thumbs(e, x, y);
        }
        if e.kind == TOUCH_DOWN && self.finger.is_none() && self.thumb.taken(x, y, self.still) {
            self.track.start(e.t_us, x, y);
            self.ask_ground = true;
            // (from below it is felt as she lets go of the glass, not as a finger comes down there)
            if !self.thumb.held() {
                self.touch_signal("commit");
            }
            return;
        }
        match e.kind {
            TOUCH_DOWN => self.down(x, y, e.value == 1, e.t_us, f),
            TOUCH_MOVE => self.moved(x, y, e.t_us),
            TOUCH_UP => self.up(x, y, e.t_us, e.code == 1),
            _ => {}
        }
    }

    /// The side key is held. (Not over what is pulled down, or while all of the glass is hers.)
    fn calls_thumb(&mut self) {
        if self.open || self.hers.is_some() || self.front == VIOLET || !self.seen {
            return;
        }
        self.ask_ground = true;
        let comes = self.thumb.called(self.still);
        self.touch_signal(if comes { "commit" } else { "tick" });
    }
    /// A finger while she is at the thumb: all of the glass is that's.
    fn thumbs(&mut self, e: &Event, x: f32, y: f32) {
        let did = match e.kind {
            TOUCH_DOWN => {
                self.track.start(e.t_us, x, y);
                self.thumb.down(x, y)
            }
            TOUCH_MOVE => {
                self.track.add(e.t_us, x, y);
                self.thumb.moved(x, y, self.still)
            }
            TOUCH_UP => {
                self.track.add(e.t_us, x, y);
                let speed = self.track.velocity().1;
                self.thumb.up(x, y, speed, e.code == 1, self.still)
            }
            _ => Did::Nothing,
        };
        if self.thumb.selected() == Some(0) && matches!(e.kind, TOUCH_DOWN | TOUCH_MOVE)
            && self.talk.phone.begin("edge") {
            self.touch_signal("press");
            return;
        }
        match did {
            Did::Nothing => {}
            Did::Meant => self.touch_signal("tick"),
            Did::Comes => self.touch_signal("commit"),
            Did::Touched(x, y) => self.sys(format!("top gives {} {}", (2.0 * x) as i32, (2.0 * y) as i32)),
            Did::Goes => self.touch_signal("tick"),
            Did::Chose(i) if thumb::HOLDS[i].2 == "talk" && self.talk() => {
                self.touch_signal("commit");
                self.thumb.goes_back(self.still);
            }
            Did::Chose(i) => {
                self.touch_signal("commit");
                // (without a Mac it is the page that finds one)
                self.sys(format!("set ui.agent {}", if self.facts.mac.is_some() { thumb::HOLDS[i].2 } else { "pair" }));
                self.sys(format!("open {VIOLET}"));
                self.chose = self.now;
                // (what stands at the camera goes, before the black is there)
                self.rest();
            }
        }
    }

    /// Caught on its way up it hangs on the finger again (and nothing can be had back any more).
    fn catches(&mut self) {
        self.open = true;
        self.under.iter_mut().for_each(Taken::forgets);
        self.leave();
        self.liquid.set(liquid::REST);
        self.all.set(1.0);
    }
    fn down(&mut self, x: f32, y: f32, pulled: bool, t: u64, f: &Typography) {
        let mut track = Tracker::default();
        track.start(t, x, y);
        let mut finger = Finger { on: On::Edge, x0: x, y0: y, x, y, h0: liquid::REST.h, hit: None, moved: false, out: false, gone: false, violet: false, fresh: false, caught: false, track };
        if self.hers.is_some() {
            return;
        }
        if self.liquid.isle.is() || !pulled && !self.liquid.cloth.on() && self.card.as_ref().is_some_and(|c| card::opens(&c.stands).is_some()) && !self.liquid.drop().is_some_and(|(at, r)| x > at - r - 6.0) {
            // (what is built: it opens, from here on under the finger; and open or on its way it is the finger's wherever that comes down)
            (finger.on, finger.h0) = (On::Isle, self.liquid.isle.at());
            if self.liquid.isle.moving() {
                self.liquid.isle.follows(finger.h0, 0.0);
            }
            self.ask_ground |= !self.liquid.isle.is();
            self.finger = Some(finger);
            return;
        }
        let [x0, y0, x1, y1] = self.beside.grip();
        if !pulled && (x0..x1).contains(&at(x)) && (y0..y1).contains(&at(y)) {
            finger.on = On::Beside;
            self.slide(1).0.down(Beside::along(y));
            self.volume_stays();
        } else if self.liquid.cloth.poured() {
            // (a word of hers that was let go too soon, on its way back: caught again)
            (finger.violet, finger.caught, finger.h0) = (true, true, self.liquid.cloth.tip.max(0.0));
        } else if self.finds.goes() {
            finger.on = On::Found;
        } else if self.liquid.cloth.on() {
            if !self.open {
                finger.fresh = true;
                self.catches();
            }
            finger.h0 = self.liquid.cloth.tip.max(0.0);
            // (what the edge keeps is asked first: it lies over all else)
            if self.under.iter_mut().any(|u| u.grabs(at(x), at(y), t)) {
                finger.on = On::Kept;
            } else {
                finger.hit = panel::hit(self, x, y);
                finger.on = match finger.hit {
                    Some(Hit::Slide(n)) => On::Slider(n),
                    Some(Hit::Tile(n) | Hit::TileKey(n)) => On::Tile(n),
                    _ => On::Panel,
                };
            }
            if let Some(Hit::Tile(id)) = finger.hit {
                // (it can go to either side; caught on its way back from one, it is that one's)
                let place = self.lying().find(|l| l.0.id == id).map(|l| (id, self.place(l.1)));
                let has = self.under.iter().position(|u| u.has(id));
                for (side, u) in self.under.iter_mut().enumerate() {
                    u.begin(place.filter(|_| has.is_none_or(|h| h == side)), at(x), at(y), t);
                }
            }
        } else {
            if self.card.is_none() {
                self.ask_ground = true;
            }
            if let Some(c) = &mut self.card {
                finger.h0 = self.liquid.h.value;
                if !pulled {
                    finger.violet = matches!(&c.stands, Stands::Small(s) | Stands::Said(s) if s.open == VIOLET && !matches!(s.what, What::Ask { .. } | What::Call { .. })) && self.front != VIOLET;
                    finger.hit = card::hit(c, f, x, y);
                    if finger.hit.is_none() && self.liquid.drop().is_some_and(|(at, r)| x > at - r - 6.0) {
                        (finger.hit, finger.violet) = (Some(Hit::Second), false);
                    }
                    if finger.hit == Some(Hit::Slide(1)) {
                        finger.on = On::Slider(1);
                    }
                    // (it is answered at once, by its tone, as every key is: a finger could rest there and nothing said that it was felt)
                    if finger.hit.is_none() && c.stands.small() {
                        self.touch.down(Hit::Word);
                        self.pressing = true;
                    }
                }
                self.until = self.until.map(|u| u.max(self.now + 1.0));
            }
        }
        if matches!(finger.hit, Some(Hit::Switch(n)) if matches!(ALL[n].does, Does::Violet("talk")))
            && self.talk.phone.begin("edge") {
            self.touch_signal("press");
            self.finger = Some(finger);
            return;
        }
        if let On::Slider(n) = finger.on {
            let (s, left) = self.slide(n);
            s.down(x - left);
        }
        if let Some(h) = finger.hit.filter(|h| !matches!(h, Hit::Slide(_) | Hit::Violet)) {
            self.touch.down(h);
            self.pressing = true;
        }
        // (the night light's key, held, is a slider)
        self.hold = match finger.hit {
            Some(Hit::Switch(NIGHT)) => Some(self.now + HOLDS),
            Some(Hit::Power) => {
                self.panel.off.aim(1.0);
                Some(self.now + OFF_HOLDS)
            }
            _ => None,
        };
        self.finger = Some(finger);
    }

    /// The key that is held grows into its slider, under the finger that is on it.
    fn hold(&mut self) {
        self.hold = None;
        if self.finger.as_ref().is_some_and(|f| f.hit == Some(Hit::Power)) {
            return self.goes_black();
        }
        let Some(f) = &mut self.finger else { return };
        (f.on, f.moved) = (On::Slider(2), true);
        let x = f.x;
        self.touch.up();
        self.panel.warm.0.aim(1.0);
        self.panel.warm.1.aim(1.0);
        self.warm.set(self.facts.warm as f32 / 100.0);
        let plan = self.plan();
        self.warm.wide(plan.w);
        let left = plan.x;
        self.warm.down(x - left);
        self.warm.begins(x - left);
        self.touch_signal("commit");
        self.night(true);
    }
    /// The power sign was held: the black goes on over all of the glass, and in it stands what switches the phone off (power.rs). The finger that held it has nothing to do with that any more.
    fn goes_black(&mut self) {
        self.finger = None;
        self.touch.up();
        self.pressing = true;
        self.touch_signal("commit");
        self.power = Some(Power::new(self.now));
        self.liquid.cloth.goes(Stop::Hers, 0.0, self.still);
    }
    /// It is not wanted: the black goes up, all of it.
    fn back_from_black(&mut self) {
        self.touch_signal("tick");
        self.close();
    }
    /// A finger while it stands there: all of the glass is that's.
    fn powers(&mut self, e: &Event, x: f32, y: f32) {
        let (now, f) = (self.now, self.f.clone());
        let Some(p) = &mut self.power else { return };
        match e.kind {
            TOUCH_DOWN => {
                if let Some(h) = p.down(&f, x, y, now) {
                    self.touch.down(h);
                    self.pressing = true;
                }
            }
            TOUCH_MOVE => {
                if let Some(kind) = p.moved(x, now) {
                    self.touch_signal(kind);
                }
            }
            TOUCH_UP => {
                let lost = e.code == 1;
                let does = p.up(now, lost);
                let on = self.touch.held().copied();
                self.touch.up();
                self.pressing = true;
                if does {
                    return self.touch_signal("commit");
                }
                match on.filter(|_| !lost && self.power.as_ref().is_some_and(|p| p.key_at(&f, x, y) == on)) {
                    Some(Hit::Off(0)) => {
                        self.touch_signal("press");
                        let still = self.still;
                        if let Some(p) = &mut self.power {
                            p.turns(still);
                        }
                    }
                    Some(Hit::Off(_)) => self.back_from_black(),
                    _ => {}
                }
            }
            _ => {}
        }
    }
    // ---------------------------------------------------------------- it is put together another way (arrange.rs)

    /// The plus: all of it moves up and gets a little larger, each with what takes it out.
    fn arranges(&mut self) {
        self.touch_signal("commit");
        self.panel.cool();
        self.warm_until = None;
        let (plan, still) = (self.plan(), self.still);
        self.arrange.begins(&plan, still);
        self.goes_as_deep();
    }
    /// The black is as long as what stands in it needs.
    fn goes_as_deep(&mut self) {
        let base = self.full();
        self.liquid.cloth.fits(base, self.still);
        let low = self.liquid.cloth.first().max(self.liquid.cloth.first() - self.liquid.cloth.base() + base);
        self.arrange.low = self.arrange.low.max(low);
    }
    /// It is as it is to be, and is kept.
    fn arranged(&mut self) {
        let (plan, still) = (self.plan(), self.still);
        self.arrange.ends(&plan, still);
        self.keeps_arranged();
        self.goes_as_deep();
    }
    fn keeps_arranged(&mut self) {
        // (as the phone comes it has a word of its own: then nothing was changed)
        let layout = &self.arrange.layout;
        let now = if *layout == Default::default() { violet::faceplate::look::USUAL.into() } else { layout.write() };
        if *layout != crate::controls::Layout::read(&self.facts.controls).unwrap_or_default() {
            self.sys(format!("set fp.controls {now}"));
            (self.facts.controls, self.wrote) = (now, Some(self.now));
        }
    }
    /// What can be put in: the black goes on over all of the glass.
    fn shows_all(&mut self) {
        self.touch_signal("commit");
        self.arrange.shows_page();
        self.liquid.cloth.goes(Stop::Hers, 0.0, self.still);
    }
    fn back_from_all(&mut self) {
        self.arrange.leaves_page();
        let base = self.full();
        self.liquid.cloth.stands_on(base);
        self.goes_as_deep();
        self.liquid.cloth.goes(Stop::Keys, 0.0, self.still);
    }
    /// A finger while it is arranged: all of the glass is that's.
    fn arranging(&mut self, e: &Event, x: f32, y: f32) {
        use arrange::On;
        let (now, plan, still) = (self.now, self.plan(), self.still);
        match e.kind {
            TOUCH_DOWN => {
                self.track.start(e.t_us, x, y);
                self.touch.up();
                if self.arrange.page {
                    let back = (x - arrange::BACK.0).hypot(y - arrange::BACK.1) < arrange::BACK.2 + 10.0;
                    let hit = if back { Some(Hit::Back) } else { self.arrange.offered(&self.wide(), x, y).map(Hit::Offer) };
                    if let Some(h) = hit.filter(|_| self.arrange.seen.value > 0.5) {
                        self.touch.down(h);
                        self.pressing = true;
                    }
                    self.arrange.finger = Some((On::Nothing, [x, y]));
                    return;
                }
                let add = (y - self.liquid.cloth.ring_rests()).abs() < 28.0 && (x - 180.0).abs() < 92.0;
                let on = if add { On::Add } else { self.arrange.hit(&plan, x, y) };
                match on {
                    On::Minus(what) => self.touch.down(Hit::Minus(what)),
                    On::Add => self.touch.down(Hit::Add),
                    On::Handle(what) => {
                        self.arrange.takes_handle(&plan, what, still);
                        self.touch_signal("press");
                    }
                    On::Control(what) => {
                        self.arrange.takes(&plan, what, x, y, now);
                        self.touch_signal("tick");
                    }
                    On::Nothing => {}
                }
                self.pressing = true;
                self.arrange.finger = Some((on, [x, y]));
            }
            TOUCH_MOVE => {
                self.track.add(e.t_us, x, y);
                let Some((on, [x0, y0])) = self.arrange.finger else { return };
                if let On::Control(_) = on {
                    self.arrange.carries(&plan, x, y, now);
                } else if let On::Handle(_) = on {
                    if let Some(did) = self.arrange.pulls_handle(&plan, [x - x0, y - y0], still) {
                        self.touch_signal("tick");
                        if did != grip::Did::Loose {
                            self.goes_as_deep();
                        }
                    }
                } else if (x - x0).hypot(y - y0) > LEAVES {
                    self.touch.leave();
                }
            }
            TOUCH_UP => {
                self.track.add(e.t_us, x, y);
                let lost = e.code == 1;
                let Some((on, [x0, y0])) = self.arrange.finger.take() else { return };
                let held = self.touch.held().copied().filter(|_| !lost && (x - x0).hypot(y - y0) <= LEAVES);
                self.touch.up();
                self.pressing = true;
                match (on, held) {
                    (On::Control(_), _) => {
                        self.arrange.carries(&plan, x, y, now);
                        let (vx, vy) = if lost { (0.0, 0.0) } else { self.track.velocity() };
                        if self.arrange.drops(&plan, [vx, vy]) {
                            self.touch_signal("tick");
                        }
                        self.goes_as_deep();
                    }
                    // (touched it is the other size, too)
                    (On::Handle(_), _) => {
                        let taps = !lost && (x - x0).hypot(y - y0) < 6.0;
                        if self.arrange.drops_handle(&plan, if lost { 0.0 } else { self.track.velocity().0 }, taps, still) {
                            self.touch_signal("tick");
                        }
                        self.goes_as_deep();
                    }
                    (_, Some(Hit::Minus(what))) => {
                        self.touch_signal("press");
                        self.arrange.takes_out(what);
                        self.goes_as_deep();
                    }
                    (_, Some(Hit::Add)) => self.shows_all(),
                    (_, Some(Hit::Offer(what))) => {
                        self.touch_signal("commit");
                        self.arrange.puts_in(&plan, what, still);
                        self.back_from_all();
                    }
                    (_, Some(Hit::Back)) => {
                        self.touch_signal("tick");
                        self.back_from_all();
                    }
                    // (pushed or pulled away, the page of all there are goes; and where nothing is, a touch ends it)
                    (On::Nothing, _) if self.arrange.page && !lost && (y - y0).abs() > 60.0 => self.back_from_all(),
                    (On::Nothing, _) if !self.arrange.page && !lost => {
                        self.touch_signal("tick");
                        self.arranged();
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    /// One picture on.
    fn arranges_on(&mut self, dt: f32) {
        let (plan, now, still) = (self.plan(), self.now, self.still);
        if self.liquid.cloth.all() {
            self.arrange.page_there(still);
        }
        let was = self.arrange.is();
        if self.arrange.step(&plan, dt, now, still) {
            self.touch_signal("tick");
            self.goes_as_deep();
        }
        // (from here on it is drawn as it is in use: once, all of it)
        self.panel.stale |= was && !self.arrange.is();
    }

    /// The night light goes on or off.
    fn night(&mut self, on: bool) {
        if self.facts.night != on {
            self.facts.night = on;
            self.sys(format!("set fp.nightLight {}", u8::from(on)));
        }
    }

    /// One of the three, as it is where it stands now, and where that begins.
    fn slide(&mut self, n: usize) -> (&mut Slider, f32) {
        let (kind, (left, w)) = match self.open {
            true if n < 2 => (THICK, self.plan().line()),
            true => (CARD, (self.plan().x, self.plan().w)),
            false if self.beside.is() => (LINE, (0.0, crate::beside::LONG)),
            false => (LINE, panel::line_in(card::ROW_OF_SOUND)),
        };
        let s = match n {
            0 => &mut self.bright,
            1 => &mut self.volume,
            _ => &mut self.warm,
        };
        s.stands(kind, w);
        (s, left)
    }
    /// A slider was moved: the phone follows at once.
    fn send(&mut self, n: usize) {
        let max = if n == 1 { self.volume_max } else { 100 };
        // (never all dark: the slider would not be seen again)
        let v = ((self.slide(n).0.level() * max as f32).round() as i32).max(if n == 0 { 2 } else { 0 });
        if v != self.sent[n] {
            self.sent[n] = v;
            if n == 1 {
                self.asked.push_back((v, self.now));
                self.asked.drain(..self.asked.len().saturating_sub(24));
            }
            self.sys(match n {
                0 => format!("brightness {v}"),
                1 => format!("volume {v}"),
                _ => format!("warm {v}"),
            });
        }
        if n == 0 {
            self.saved = None;
        }
    }

    fn moved(&mut self, x: f32, y: f32, t: u64) {
        let Some(f) = &mut self.finger else { return };
        f.track.add(t, x, y);
        (f.x, f.y) = (x, y);
        if let On::Kept | On::Tile(_) = f.on {
            self.under.iter_mut().for_each(|u| _ = u.follow(at(x), at(y), t));
        }
        if f.on == On::Kept {
            return;
        }
        let (dx, dy) = (x - f.x0, y - f.y0);
        if f.on == On::Isle {
            if !f.moved && dx.hypot(dy) < 5.0 || self.to_her.is_some() {
                return;
            }
            if !std::mem::replace(&mut f.moved, true) {
                f.y0 = y - dy.clamp(-1.0, 1.0);
                self.isle_comes();
            }
            if let Some(f) = &self.finger {
                self.liquid.isle.follows(f.h0, y - f.y0);
            }
            return;
        }
        if f.on == On::Found {
            // (who taps the field twice wants the search. Pulled, the black is the finger's from here on, and the field comes back with it)
            if dy.abs() >= 6.0 && self.liquid.cloth.on() {
                let h0 = self.liquid.cloth.tip.max(0.0);
                (f.on, f.hit, f.fresh, f.moved, f.h0, f.y0) = (On::Panel, None, true, true, h0, y);
                self.liquid.cloth.follows(h0, x - liquid::HALF_W);
                self.finds.back();
                self.catches();
            }
            return;
        }
        if f.on == On::Beside {
            if !f.moved && dy.abs() < 2.0 {
                return;
            }
            let begins = !std::mem::replace(&mut f.moved, true);
            let s = self.slide(1).0;
            if begins {
                s.begins(Beside::along(y - dy.clamp(-1.0, 1.0)));
            }
            let felt = s.pull(Beside::along(y));
            self.send(1);
            if let Some(kind) = felt {
                self.touch_signal(kind);
            }
            return;
        }
        // a key is let go where the finger leaves it; only up or down moves all of it
        let key = matches!(f.hit, Some(Hit::Switch(_) | Hit::Key(_) | Hit::TileKey(_) | Hit::More | Hit::Power));
        if !f.moved && key && dy.abs() < 9f32.max(dx.abs()) {
            let out = dx.hypot(dy) > LEAVES;
            if out != f.out {
                f.out = out;
                self.hold = None;
                if out { self.touch.leave() } else { self.touch.back() }
                self.pressing = true;
            }
            return;
        }
        if !f.moved {
            let slop = if matches!(f.on, On::Slider(_)) { 2.0 } else { 6.0 };
            if dx.hypot(dy) < slop {
                return;
            }
            f.moved = true;
            // up or down on a slider or a tile moves all of it, not them
            // (a tile goes to the side only if the finger clearly does: taken.rs asks for as much)
            let across = if let On::Tile(_) = f.on { 1.0 / 1.2 } else { 1.2 };
            if dy.abs() > dx.abs() * across && self.open || (!self.open && f.on != On::Edge && dy.abs() > dx.abs() * 1.6) {
                if let On::Slider(n) = f.on {
                    [&mut self.bright, &mut self.volume, &mut self.warm][n].leave();
                }
                self.under.iter_mut().for_each(Taken::close);
                f.on = if self.open { On::Panel } else { On::Edge };
                f.hit = None;
            } else if let On::Tile(_) = f.on {
                f.hit = None;
            } else if f.on == On::Edge || f.on == On::Panel {
                f.hit = None;
            }
            // (from here on, without a jump by what it took to know)
            (f.x0, f.y0) = (x - dx.clamp(-1.0, 1.0), y - dy.clamp(-1.0, 1.0));
            let (hit, from, on) = (f.hit, f.x0, f.on);
            if let On::Slider(n) = on {
                let (s, left) = self.slide(n);
                s.begins(from - left);
            }
            if hit.is_none() {
                self.touch.up();
                (self.pressing, self.hold) = (true, None);
            }
        }
        let Some(f) = &self.finger else { return };
        let (dy, h0, gone) = (y - f.y0, f.h0, f.gone);
        match f.on {
            On::Slider(n) => {
                let (s, left) = self.slide(n);
                let before = s.level();
                let mut felt = s.pull(x - left);
                // Brightness stays continuous. The slider already feels its endpoints.
                if n == 0 && felt.is_none() {
                    let after = s.level();
                    if [0.25, 0.5, 0.75].into_iter().any(|v| before < v && after >= v || before > v && after <= v) {
                        felt = Some("tick");
                    }
                }
                self.send(n);
                if let Some(kind) = felt {
                    self.touch_signal(kind);
                }
                self.until = self.until.map(|_| self.now + VOLUME_STAYS);
                self.warm_until = None;
            }
            // (taken.rs has it where the finger was at the moment of each picture)
            On::Tile(_) | On::Kept | On::Beside | On::Isle | On::Found => {}
            On::Panel if gone => {}
            On::Panel => {
                self.liquid.cloth.follows(h0 + dy, x - liquid::HALF_W);
                if self.liquid.cloth.tip > HERS.max(self.liquid.cloth.first() + HERS_LET_GO) {
                    self.hers(self.speed());
                }
            }
            On::Edge if gone => {}
            On::Edge if dy < 0.0 && !self.finger.as_ref().is_some_and(|f| f.caught) => {
                // (up over where it was pulled from: nothing of it is left)
                self.liquid.cloth.goes(Stop::Up, 0.0, true);
                if let Some(stands) = self.card.as_mut().map(|c| { c.here.set((1.0 + dy / 60.0).clamp(0.0, 1.0)); c.stands.clone() }) {
                    let s = self.size_of(&stands);
                    self.liquid.set(Shape { h: (h0 + dy).max(liquid::REST.h), ..s });
                }
            }
            On::Edge => {
                // it comes out of the edge from the first point on, under the finger; what hung there draws itself together into the drop, and
                // is gone by the time there is anything in the black. (A word of hers stays: the black goes over it, her ring comes out of it.)
                let (violet, caught, y0) = self.finger.as_ref().map_or((false, false, 0.0), |f| (f.violet, f.caught, f.y0));
                if !self.liquid.cloth.on() {
                    match self.card.as_ref().filter(|_| violet) {
                        Some(c) => {
                            let ring = card::ring_in(&c.stands, &self.f);
                            self.liquid.cloth.pours(ring);
                        }
                        None => self.liquid.cloth.begins(),
                    }
                }
                self.liquid.cloth.follows(if caught { h0 + dy } else { cloth::pulled(y0, dy) }, x - liquid::HALF_W);
                if let Some(stands) = self.card.as_mut().map(|c| { c.here.set((1.0 - (dy - 6.0) / 34.0).clamp(0.0, 1.0)); c.stands.clone() }) {
                    if !violet {
                        let (s, k) = (self.size_of(&stands), smoothstep(8.0, TAKES, dy));
                        let to = |a: f32, b: f32| a + (b - a) * k;
                        self.liquid.set(Shape { x: to(s.x, liquid::REST.x), w: to(s.w, liquid::REST.w), h: to(s.h, liquid::REST.h), r: to(s.r, liquid::REST.r), k: to(s.k, liquid::REST.k) });
                    }
                }
                if violet {
                    if self.liquid.cloth.tip > HERS {
                        self.to_violet(self.speed());
                    }
                } else if dy > TAKES {
                    self.takes(y);
                }
            }
        }
    }
    /// How fast the finger is, down.
    fn speed(&self) -> f32 {
        self.finger.as_ref().map_or(0.0, |f| f.track.velocity().1.clamp(-2600.0, 2600.0))
    }

    /// All of it comes behind what the finger pulled; the finger keeps it.
    fn takes(&mut self, y: f32) {
        self.comes();
        let h0 = self.liquid.cloth.tip.max(0.0);
        if let Some(f) = &mut self.finger {
            (f.on, f.hit, f.fresh, f.h0, f.y0) = (On::Panel, None, true, h0, y);
        }
    }

    fn up(&mut self, x: f32, y: f32, t: u64, lost: bool) {
        self.moved(x, y, t);
        let Some(f) = self.finger.take() else { return };
        let (vx, vy) = f.track.velocity();
        let dy = f.y - f.y0;
        self.touch.up();
        (self.pressing, self.hold) = (true, None);
        if f.on == On::Found {
            return;
        }
        if f.on == On::Isle {
            if self.to_her.is_some() {
                return;
            }
            if self.liquid.isle.is_speech() {
                return self.speech_let_go(f.moved, dy, vy, lost);
            }
            if f.moved && !lost && self.liquid.isle.at() <= 0.0 && dy + vy * 0.12 < -26.0 {
                // (pushed up into the glass it is put away, as every word)
                self.liquid.isle.goes(false, 0.0, true);
                self.over(true);
            } else if f.moved {
                let opens = self.liquid.isle.lets_go(if lost { 0.0 } else { vy });
                self.touch_signal(if opens { "commit" } else { "tick" });
            } else if lost {
                self.liquid.isle.goes(self.liquid.isle.open(), 0.0, self.still);
            } else if !self.liquid.isle.open() {
                self.isle_comes();
                self.touch_signal("press");
                self.liquid.isle.goes(true, 0.0, self.still);
            } else {
                match self.liquid.isle.hit(x, y) {
                    isle::Hit::Ring => self.isle_to_her(),
                    isle::Hit::Beside => {
                        self.touch_signal("tick");
                        self.liquid.isle.goes(false, 0.0, self.still);
                    }
                    isle::Hit::Within => self.liquid.isle.goes(true, 0.0, self.still),
                }
            }
            return;
        }
        if f.on == On::Beside {
            let along = Beside::along(y);
            let s = self.slide(1).0;
            // (a touch on the speaker is none on the line)
            let felt = if f.moved {
                s.up(if lost { 0.0 } else { -vy })
            } else if (-10.0..=s.w + 20.0).contains(&along) && !lost {
                s.tap(along)
            } else {
                s.leave();
                None
            };
            self.send(1);
            if let Some(kind) = felt {
                self.touch_signal(kind);
            }
            return self.volume_stays();
        }
        if let On::Slider(n) = f.on {
            let (s, left) = self.slide(n);
            // (a touch on a line's sign, or on its figure, is none on the line)
            let felt = if f.moved {
                s.up(if lost { 0.0 } else { vx })
            } else if (-12.0..=s.w + 12.0).contains(&(x - left)) {
                s.tap(x - left)
            } else {
                s.leave();
                None
            };
            self.send(n);
            if let Some(kind) = felt {
                self.touch_signal(kind);
            }
            self.until = self.until.map(|_| self.now + VOLUME_STAYS);
            if n == 2 {
                // (kept only now: the way there was shown, not written down)
                let warm = (self.warm.level() * 100.0).round() as i32;
                self.facts.warm = warm;
                self.sys(format!("set fp.nightWarm {warm}"));
                self.warm_until = Some(self.now + WARM_STAYS);
            }
            return;
        }
        if let On::Tile(_) | On::Kept = f.on {
            for side in 0..2 {
                if lost {
                    self.under[side].close();
                } else if self.under[side].release(at(x), at(y), t) {
                    // (this one, and not one that is on its way there still)
                    if let Some(id) = self.under[side].going() {
                        self.thrown_away(side, id);
                    }
                }
            }
        }
        if f.gone || f.out {
            return;
        }
        match f.on {
            On::Tile(_) if f.moved => {}
            On::Kept => {}
            On::Panel if f.moved => {
                let c = &mut self.liquid.cloth;
                let (tip, first) = (c.tip, c.first());
                let speed = if lost { 0.0 } else { vy.clamp(-2600.0, 2600.0) };
                let (down, up) = (speed > THROWN, speed < -THROWN);
                let hers = tip > if f.fresh { first.max(SHORTEST) } else { first } + HERS_LET_GO && !up || down && tip > first - 20.0 && !f.fresh;
                let stays = if f.fresh { down || !up && tip > first * GOES_ON } else { !up && tip > first * 0.78 };
                if hers && !lost {
                    self.hers(speed);
                } else if stays || lost && !f.fresh {
                    c.goes(Stop::Keys, speed, self.still);
                } else {
                    self.close_at(speed);
                }
            }
            On::Edge if f.moved => {
                if !lost && f.violet && (dy > TO_VIOLET && !f.caught && vy > -160.0 || f.caught && vy > THROWN) {
                    return self.to_violet(vy.clamp(0.0, 2600.0));
                }
                if !lost && !f.violet && dy > 0.0 && dy + vy * 0.19 > COMES_LET_GO {
                    self.takes(y);
                    self.liquid.cloth.goes(Stop::Keys, vy.clamp(0.0, 2600.0), self.still);
                    return;
                }
                if self.liquid.cloth.on() {
                    self.liquid.cloth.goes(Stop::Up, vy.clamp(-2600.0, 0.0), self.still);
                }
                match &mut self.card {
                    None => {
                        self.liquid.to(liquid::REST, Some(BACK));
                        self.next();
                    }
                    Some(_) if !lost && dy + vy * 0.12 < -26.0 => self.over(true),
                    Some(c) => {
                        c.here.aim(1.0);
                        let stands = c.stands.clone();
                        let s = self.size_of(&stands);
                        self.liquid.to(s, Some(BACK));
                        self.until = self.until.map(|u| u.max(self.now + 1.2));
                    }
                }
            }
            _ if lost => {}
            _ => self.tap(f.hit, x, y),
        }
    }

    /// The island is opened: what else stood at the edge makes room, and it has what is to be said in it.
    fn isle_comes(&mut self) {
        self.beside.go(self.still);
        self.liquid.beside(None, self.still);
        self.isle_says();
    }
    fn isle_says(&mut self) {
        if let Some(s) = self.card.as_ref().and_then(|c| card::opens(&c.stands)) {
            let s = s.clone();
            self.liquid.isle.says(&s, (self.liquid.w.target, self.liquid.h.target), &self.f);
        }
    }
    /// Her ring in it was touched: the black goes on down over all of the glass, and her page comes out of it.
    fn isle_to_her(&mut self) {
        self.touch_signal("commit");
        if let Some(key) = self.card.as_ref().map(|c| c.key.clone()) {
            self.tell(&key, "tap");
        }
        self.sys(format!("open {VIOLET}"));
        self.liquid.isle.hers();
        self.to_her = Some(self.now);
    }
    /// Where a tile lies that is so far down from the first one's place, in device pixels.
    fn place(&self, y: f32) -> Rect {
        let p = self.plan();
        violet::faceplate::bounds(p.x, violet::faceplate::snap(p.tiles + y), p.w, panel::TILE_H)
    }
    /// A tile was let go of to a side, and goes under the edge there. (27 December, the owner: "in the control center I want to be able to swipe the 'listening', 'at your thumb' or whatever container pill there is ... by
    /// swiping remove it from there smoothly".) The edge keeps one: what it kept until now is gone for good. And she does not hear on while one thinks about it: thrown out, "Listening" is over, and nothing of it is kept.
    fn thrown_away(&mut self, side: usize, id: usize) {
        self.for_good();
        self.under[1 - side].forgets();
        let hears = |l: &Lasting| matches!(l.say.what, What::Word { with: With::Voice, .. }) && l.say.open == VIOLET;
        if self.tiles.iter().any(|t| t.id == id && self.lasting.iter().any(|l| l.key == t.key && hears(l))) {
            self.over_with(side, id);
        }
        self.places();
    }
    /// What goes under the edge cannot be had back.
    fn over_with(&mut self, side: usize, id: usize) {
        self.under[side].for_good();
        if let Some(t) = self.tiles.iter_mut().find(|t| t.id == id) {
            let key = std::mem::replace(&mut t.key, GONE.into());
            self.thrown_out(&key);
        }
    }
    /// The seven seconds are over, another one was thrown out, or all of it goes up: what the edge kept means now what it means to throw it out.
    fn for_good(&mut self) {
        if let Some(t) = self.thrown.take() {
            self.thrown_out(&t.tile.key);
        }
    }
    /// What became of a tile that went to a side.
    fn became(&mut self, side: usize, did: taken::Did) {
        match did {
            taken::Did::Takes(id) => {
                let Some(i) = self.tiles.iter().position(|t| t.id == id) else { return };
                let tile = self.tiles.remove(i);
                self.tiles[i..].iter_mut().for_each(|t| goes_by(&mut t.y, -panel::PITCH));
                if tile.key != GONE && !self.under[side].gives_back(id) {
                    // (another one was thrown out meanwhile, and that is the one that can be had back)
                    self.thrown_out(&tile.key);
                } else if tile.key != GONE {
                    self.for_good();
                    // (what goes on has no other tile meanwhile)
                    self.lasting.iter_mut().filter(|l| l.key == tile.key).for_each(|l| l.out = true);
                    self.thrown = Some(Thrown { tile, side, from: i, at: i, y: Motion::at(0.0) });
                }
                self.panel.stale = true;
            }
            taken::Did::Brings => {
                let Some(Thrown { mut tile, from, at, y, .. }) = self.thrown.take() else { return };
                let at = at.min(self.tiles.len());
                if let Some(l) = self.lasting.iter_mut().find(|l| l.key == tile.key) {
                    // (as it is by now)
                    (l.out, tile.stands) = (false, Stands::Said(l.say.clone()));
                }
                tile.y = y;
                goes_by(&mut tile.y, from as f32 * panel::PITCH);
                tile.y.aim(at as f32 * panel::PITCH);
                self.tiles[at..].iter_mut().for_each(|t| goes_by(&mut t.y, panel::PITCH));
                self.tiles.insert(at, tile);
                self.panel.stale = true;
            }
            taken::Did::Gone if self.thrown.as_ref().is_some_and(|t| t.side == side) => {
                self.for_good();
                self.places();
            }
            _ => {}
        }
    }
    /// What lies there moves: into its place, under the edge, or out of there again; and the edge of all of it goes along.
    fn tiles_step(&mut self, dt: f32) {
        let both = |a: Rect, b: Rect| if a.is_empty() { b } else if b.is_empty() { a } else { a.union(b) };
        let strips = |e: &Edge| e.under.iter().flat_map(Taken::strips).fold(NOTHING, both);
        if !self.open && !self.liquid.cloth.on() {
            // (all of it is up: nothing is on its way any more)
            if !self.under.iter().all(Taken::is_empty) {
                self.tiles.retain(|t| t.key != GONE);
                self.under = panel::under(self.liquid.cloth.slim);
                self.places();
            }
            for t in self.tiles.iter_mut().filter(|t| t.y.moving() || t.comes.moving()) {
                t.y.set(t.y.target);
                t.comes.set(1.0);
            }
            self.stirred = NOTHING;
            return;
        }
        let (was, moves) = (strips(self), self.under.iter().any(Taken::animating));
        let mut all = self.under.iter().any(Taken::closing);
        for t in &mut self.tiles {
            all |= t.y.moving() || t.comes.moving();
            if self.still {
                // (somebody who wants no movement: everything is where it belongs)
                t.y.set(t.y.target);
                t.comes.set(1.0);
            } else {
                t.y.step_evenly(dt, &cloth::CLOSES_UP, liquid::PACE);
                t.comes.step(dt, &TILE_COMES, 0.004);
            }
        }
        if let Some(t) = &mut self.thrown {
            all |= t.y.moving();
            t.y.step_evenly(dt, &cloth::CLOSES_UP, liquid::PACE);
        }
        // (as the others close up over one, or make room for it, the black's lower edge goes along, in the same picture; only as one is gone for good it gets shorter by itself)
        let base = self.full();
        let did = self.under.each_mut().map(Taken::advance);
        all |= did.iter().any(|d| *d != taken::Did::Nothing);
        (0..2).filter(|side| did[*side] != taken::Did::Gone).for_each(|side| self.became(side, did[side]));
        let more = self.full() - base;
        if more != 0.0 {
            self.liquid.cloth.goes_along(more);
        }
        (0..2).filter(|side| did[*side] == taken::Did::Gone).for_each(|side| self.became(side, did[side]));
        // (where each lies by now, for what is under a finger; and the hills stand no further down than the black's sides go)
        let (top, foot) = (self.plan().tiles - 20.0, self.liquid.cloth.base() + 10.0);
        let went = self.thrown.as_ref().map_or(0.0, |t| t.y.value);
        for u in &self.under {
            u.between(top, foot);
            u.scrolled(-went);
            for (t, y, _) in self.lying().filter(|l| u.has(l.0.id)) {
                u.row(t.id, self.place(y), panel::PITCH);
            }
        }
        let now = strips(self);
        self.stirred = if all { both(panel::tiles_area(self), both(was, now)) } else if moves { both(was, now) } else { NOTHING };
        self.stirs += usize::from(moves);
    }
    /// What it means. What was said has been read. What goes on goes on, only its tile is gone until it is something else (`Lasting::out`): music plays, a timer rings at its end, what is tried is there until the phone is locked.
    /// But she does not hear on without a sign: with "Listening" the talk ends, as with the cross on her own page (apps/open/agent/src/edge.rs `top_answered`). And a question is put away, not answered.
    fn thrown_out(&mut self, key: &str) {
        self.waiting.retain(|w| w.0 != key);
        let Some(l) = self.lasting.iter_mut().find(|l| l.key == key) else { return };
        l.out = true;
        let what = match l.say.what {
            What::Word { with: With::Voice, .. } if l.say.open == VIOLET => "end",
            What::Ask { .. } => {
                l.away = true;
                "away"
            }
            _ => return,
        };
        self.tell(key, what);
    }

    /// The word of what is tried may stand at the edge from now on.
    fn showed(&mut self) {
        if self.shows.is_some_and(|s| s.0 == Shows::Keys) {
            self.lasting.iter_mut().filter(|l| matches!(l.say.what, What::Try { .. })).for_each(|l| l.away = false);
        }
    }
    #[cfg(test)]
    pub fn yet_to_show(&self) -> bool {
        self.shows.is_some()
    }
    #[cfg(test)]
    pub fn show_for_test(&mut self, stands: Stands) {
        self.show("test", stands);
        self.until = None;
    }
    #[cfg(test)]
    pub fn lasting_keys(&self) -> Vec<&str> {
        self.lasting.iter().map(|l| l.key.as_str()).collect()
    }
    /// What is tried comes by itself, as soon as Home is there and no finger; and once it has gone again it is asked whether it stays.
    fn shows_itself(&mut self) {
        let Some((what, at)) = self.shows else { return };
        let free = self.front == HOME && self.seen && !self.open && !self.liquid.cloth.on() && self.hers.is_none() && !self.thumb.on() && !self.held();
        match at {
            _ if !free => self.shows = Some((what, None)),
            None => self.shows = Some((what, Some(self.now + if let Shows::Asks(after) = what { after } else { SHOWS }))),
            Some(at) if self.now < at => {}
            Some(_) => {
                self.showed();
                self.shows = (!matches!(what, Shows::Asks(_))).then_some((Shows::Asks(ASKS), None));
                match what {
                    Shows::Keys => {
                        self.comes();
                        self.liquid.cloth.goes(Stop::Keys, SHOWN, self.still);
                    }
                    Shows::Her => self.calls_thumb(),
                    // (where something else stands at the edge, it is asked when somebody touches it)
                    Shows::Asks(_) => {
                        if let Some((key, Stands::Small(say @ Say { what: What::Try { .. }, .. }))) = self.card.as_ref().filter(|c| c.kept.is_none()).map(|c| (c.key.clone(), c.stands.clone())) {
                            self.show(&key, Stands::Said(say));
                        }
                    }
                }
            }
        }
    }

    /// What is tried stays. Its name stands still where it is, a check comes in the place of Keep, and a second later it is gone; the question closes to its name and a check. Home hears of it, and has nothing more to say.
    fn keeps(&mut self, key: &str, name: &str) {
        const DONE: &str = ".kept";
        self.touch_signal("commit");
        self.tell(key, "yes");
        (self.shows, self.chosen) = (None, None);
        self.lasting.retain(|l| l.key != key);
        self.drop_tile(key);
        match self.card.as_mut().filter(|c| c.key == key && c.stands.small()) {
            Some(c) => {
                (c.key, c.kept) = (DONE.into(), Some(self.now));
                self.until = Some(self.now + STAYS_NOW);
            }
            None => self.show(DONE, Stands::Small(Say::word(name, With::Check).stays(1))),
        }
    }

    /// A small thing that was touched: it opens under the camera for a while; a word leads to what it speaks of.
    fn enlarge(&mut self, key: &str, say: Say) {
        if matches!(say.what, What::Try { .. }) {
            self.touch_signal("tick");
            return self.show(key, Stands::Said(say));
        }
        if matches!(say.what, What::Word { .. }) {
            self.act(key, &Stands::Small(say), false, "");
        } else {
            self.show(key, Stands::Said(say));
            self.until = Some(self.now + STAYS);
        }
    }

    fn tap(&mut self, hit: Option<Hit>, x: f32, y: f32) {
        if self.open {
            match hit {
                Some(Hit::Switch(n)) => self.switch(n),
                Some(Hit::Violet) => self.hers(0.0),
                Some(Hit::Find) => self.find(),
                Some(Hit::More) => self.arranges(),
                // (it has to be held: touched, it only shows that it is there)
                Some(Hit::Power) => {
                    self.touch_signal("tick");
                    self.panel.off.to(0.0, 7.0);
                }
                Some(Hit::TileKey(n) | Hit::Tile(n)) => {
                    let Some(t) = self.tiles.iter().find(|t| t.id == n) else { return };
                    let (key, stands, app) = (t.key.clone(), t.stands.clone(), t.app.clone());
                    self.touch_signal("press");
                    self.act(&key, &stands, matches!(hit, Some(Hit::TileKey(_))), &app);
                }
                _ if y > self.liquid.cloth.at(x) => self.close(),
                _ => {}
            }
            return;
        }
        let Some(c) = &self.card else { return self.liquid.kick(260.0) };
        let (key, stands) = (c.key.clone(), c.stands.clone());
        match hit {
            // (they change places: the drop is the bead now, and what was that hangs beside it)
            Some(Hit::Second) => {
                let Some((key, say)) = self.second.clone() else { return };
                self.touch_signal("press");
                self.chosen = Some(key.clone());
                self.show(&key, Stands::Small(say));
            }
            Some(Hit::Key(n)) => {
                if let (Stands::Said(Say { what: What::Try { title, .. }, .. }) | Stands::Small(Say { what: What::Try { title, .. }, .. }), 1) = (&stands, n) {
                    return self.keeps(&key, title);
                }
                self.touch_signal("press");
                match (&stands, n) {
                    (Stands::Said(Say { what: What::Ask { .. } | What::Try { .. }, .. }), n) => {
                        self.tell(&key, if n == 1 { "yes" } else { "no" });
                        self.hush(&key);
                    }
                    (Stands::Low { .. }, _) => {
                        self.saved = Some(self.facts.bright);
                        let saved = self.saved;
                        self.bright.set(DIM as f32 / 100.0);
                        self.send(0);
                        self.saved = saved;
                        self.next();
                    }
                    (Stands::Said(Say { what: What::Music { .. }, .. }), n) => self.tell(&key, if n == 1 { "next" } else { "key" }),
                    // (the phone's own: runtime/open/topedge.rs `session_answer`)
                    (Stands::Said(Say { what: What::Call { .. }, .. }), n) => self.tell(&key, if n == 1 { "end" } else { "key" }),
                    _ => self.act(&key, &stands, true, ""),
                }
            }
            _ if c.kept.is_some() => {}
            _ if stands.talk() && self.front != VIOLET => self.ends_talk(),
            _ if stands.small() => {
                // small: a touch makes it large, or leads to what it speaks of
                let say = match stands {
                    Stands::Small(s) | Stands::Said(s) => s,
                    // (it said all there is)
                    Stands::Plugged { .. } => return self.over(false),
                    _ => return,
                };
                self.enlarge(&key, say);
            }
            _ if matches!(&stands, Stands::Said(Say { what: What::Try { .. }, .. })) => self.over(false),
            _ => {
                let app = note_app(&key).to_string();
                self.act(&key, &stands, false, &app);
            }
        }
    }

    /// What a touch on a card or a tile does: its key's answer, or what it leads to.
    fn act(&mut self, key: &str, stands: &Stands, by_key: bool, app: &str) {
        let (Stands::Said(s) | Stands::Small(s)) = stands else { return self.liquid.kick(260.0) };
        let (open, ends) = (s.open.clone(), matches!(s.what, What::Note { share: None, .. }));
        match (&s.what, by_key) {
            (What::Timer { .. }, true) => {
                self.end_timer();
                self.next();
                return;
            }
            (What::Try { .. }, true) => return self.keeps_there(key),
            // (from a tile the question comes out again, to be answered there)
            (What::Ask { .. } | What::Try { .. }, _) if self.open => {
                if let Some(l) = self.lasting.iter_mut().find(|l| l.key == key) {
                    (l.small, l.away) = (false, false);
                }
                self.shows = None;
                return self.close();
            }
            (What::Music { .. } | What::Call { .. }, true) => return self.tell(key, "key"),
            _ => {}
        }
        if by_key && !self.still && matches!(s.what, What::Note { runs: true, .. }) {
            // what went comes back: the phone reads all of an application again before it trusts it, and nothing moves meanwhile. The
            // liquid goes home first
            self.late = Some((self.now + GOES_FIRST, key.into()));
        } else if key.starts_with('.') || app.is_empty() {
            self.tell(key, if by_key { "key" } else { "tap" });
        }
        // a touch on it opens what it leads to; its key is answered by whoever said it
        // (not an app's live session on her purple screen: that is the app's call, and the black of her own page does not pour for it)
        if open == VIOLET && !by_key && !self.open && !matches!(s.what, What::Call { .. }) && self.card.as_ref().is_some_and(|c| c.key == key) {
            // (it was told above who was touched)
            self.out.pop_if(|l| l.starts_with("top tell "));
            return self.to_violet(0.0);
        }
        if !open.is_empty() && !by_key {
            self.sys(format!("open {open}"));
        } else if !by_key {
            return self.liquid.kick(260.0);
        }
        if ends {
            self.waiting.retain(|w| w.0 != key);
            self.drop_tile(key);
        }
        if self.open {
            self.close();
        } else if ends {
            self.next();
        }
    }

    /// The search is Home's: the field goes to where that has its own, everything else gives way to it, and Home comes to the front with its search (find.rs).
    fn find(&mut self) {
        self.touch_signal("press");
        if self.still || !violet::faceplate::studio::on() {
            self.sys("home search");
            return self.close();
        }
        self.finds.begins(self.now, self.liquid.cloth.slim);
        self.liquid.cloth.goes(Stop::Field, 0.0, false);
        self.closed();
    }
    fn powers_on(&mut self, dt: f32) {
        // (a finger that lets go of its sign, or leaves it)
        if self.hold.is_none() && self.panel.off.target != 0.0 {
            self.panel.off.aim(0.0);
        }
        let covers = self.liquid.cloth.all();
        let Some(p) = &mut self.power else { return };
        if covers && self.open {
            // (what stood in the black is not seen again on the way up)
            self.all.set(0.0);
            self.bare = true;
            p.covered(self.still);
        }
        let (line, alone) = p.step(dt, self.now, self.still);
        if p.over() {
            self.power = None;
        }
        if let Some(line) = line {
            self.sys(line);
        }
        if alone {
            self.back_from_black();
        }
    }
    fn finds(&mut self, dt: f32) {
        if !self.finds.is() {
            return;
        }
        self.finds.step(dt);
        if !self.liquid.cloth.on() || self.thumb.on() {
            return self.finds.over();
        }
        if self.finds.asks(self.foot, self.now) {
            self.sys("home search");
        }
        if self.finds.there(self.now) {
            self.liquid.cloth.goes(Stop::Up, 0.0, false);
        }
    }

    fn leads(&mut self, path: &str) {
        self.sys(format!("open {path}"));
        self.close();
    }
    #[cfg(test)]
    pub fn switches(&mut self, n: usize) {
        self.switch(n);
    }
    fn switch(&mut self, n: usize) {
        if matches!((ALL[n].does, self.facts.wifi, self.facts.bluetooth),
            (Does::Wifi, Radio::Pending, _) | (Does::Bluetooth, _, Radio::Pending)) {
            return;
        }
        self.touch_signal("commit");
        match ALL[n].does {
            Does::Wifi | Does::Bluetooth => {
                let (name, state) = match ALL[n].does {
                    Does::Wifi => ("wifi", self.facts.wifi),
                    _ => ("bluetooth", self.facts.bluetooth),
                };
                match state {
                    Radio::On => self.sys(format!("radios {name} off")),
                    Radio::Off => self.sys(format!("radios {name} on")),
                    Radio::Pending => {}
                    Radio::Unavailable => {
                        self.sys(format!("set ui.settings {name}"));
                        self.leads("/apps/settings");
                    }
                }
            }
            Does::Night => self.night(!self.facts.night),
            Does::Dark => {
                self.facts.dark = !self.facts.dark;
                let dark = self.facts.dark;
                self.sys(format!("appearance {}", if dark { "dark" } else { "light" }));
                // (the page under it turns: once it has, the edge asks how dark it is)
                (self.ground_at, self.grounds) = (Some(self.now + TURNS), GROUNDS.len());
            }
            // (and as loud as it was)
            Does::Silent => {
                let level = self.volume.level();
                let to = if level > 0.0 { 0.0 } else { self.loud.unwrap_or(0.4) };
                self.loud = (level > 0.0).then_some(level).or(self.loud);
                self.volume.set(to);
                self.send(1);
            }
            Does::Violet("talk") if self.talk() => self.close(),
            // (without a Mac it is the page that finds one)
            Does::Violet(what) => {
                self.sys(format!("set ui.agent {}", if self.facts.mac.is_some() { what } else { "pair" }));
                self.leads(VIOLET);
            }
            Does::Lock => {
                self.close();
                self.sys("lock");
            }
            Does::Timer(_) if self.times() => self.end_timer(),
            Does::Timer(seconds) => self.say("timer", Say::timer(seconds)),
            Does::Opens(path) => self.leads(path),
            Does::Line(_) => {}
        }
        self.panel.stale = true;
        self.sys("look");
    }

    // ---------------------------------------------------------------- time

    /// What somebody has of her at the foot of Home: that she stands there, what her button is, or that a finger pulls her up from below. (Where her button stands it is that which a finger from below finds.)
    pub fn wears(&mut self, look: &violet::faceplate::look::Look) {
        self.at_thumb = look.settings.is("violet", "thumb");
        self.from_below = look.settings.is("violet", "below");
        self.thumb.lights(crate::lit::of(look.settings.get("button")), look.settings.dark_appearance());
    }

    pub fn step(&mut self, now: f64, dt: f32) {
        self.wakes(now);
        self.liquid.step(dt);
        self.finds(dt);
        self.powers_on(dt);
        self.arranges_on(dt);
        // (she sits at the foot of Home, and nowhere else; and what is pulled down over Home has all of it)
        let there = self.foot && self.front == HOME && self.seen && !self.open && self.hers.is_none();
        self.thumb.sit(self.at_thumb && there, self.still);
        self.thumb.waits(self.from_below && there, self.still);
        self.thumb.step(dt, now);
        self.beside.step(dt);
        if self.still && self.beside.there() {
            self.beside.come(true);
        }
        if self.beside.until.is_some_and(|u| now >= u) && self.finger.is_none() {
            self.beside.go(self.still);
        }
        if self.gathers.is_some_and(|t| now >= t) || self.rests_at.is_some_and(|t| now >= t) {
            self.gathers = None;
            self.next();
        }
        if self.isle_was != self.liquid.isle.is() {
            self.isle_was = !self.isle_was;
            if !self.isle_was {
                // (it is the word again: what came meanwhile is said now)
                self.part();
                self.beside();
                self.next();
            }
        }
        if self.liquid.isle.covers() {
            self.leave();
            self.old.clear();
            self.her = Her::default();
            (self.open, self.hers) = (true, self.to_her.take());
            self.all.set(0.0);
            self.liquid.isle.gone();
            self.isle_was = false;
            self.liquid.set(liquid::REST);
            self.liquid.beside(None, true);
            self.liquid.cloth.goes(Stop::Hers, 0.0, true);
        }
        let two = self.second.is_some();
        let sign = self.card.as_ref().filter(|_| !self.liquid.cloth.on() || self.liquid.cloth.poured()).and_then(|c| card::her(&c.stands, &self.f, two));
        let first = self.liquid.w.value < 40.0;
        if let (Some((her::Sign::Made(_), _)), Some(c)) = (&sign, &self.card) {
            self.her.grown = c.grown.is();
        } else if let (Some((her::Sign::Ring(violet::faceplate::ring::Mode::Fetch), _)), Some(c)) = (&sign, &self.card) {
            self.her.closes(c.grown.is());
        }
        (self.her.loops, self.her.built) = (self.card.as_ref().is_none_or(|c| c.stands.share().is_none()), self.blooms.is_some());
        self.her.stands(sign, now + self.panel.ahead, if first { 0.09 } else { 0.0 }, self.still);
        self.her.step(dt, now + self.panel.ahead, self.level);
        self.shows_itself();
        self.talk_step();
        if self.thumb.covers() {
            // (from here on it is as if all of it had been pulled down: her page comes out of the black)
            self.leave();
            self.thumb.gone();
            (self.open, self.hers) = (true, Some(self.chose));
            self.all.set(0.0);
            self.liquid.set(liquid::REST);
            self.liquid.beside(None, true);
            self.liquid.cloth.goes(Stop::Hers, 0.0, true);
        }
        if let Some(c) = &mut self.card {
            if c.wait > 0.0 {
                c.wait -= dt;
                if c.wait <= 0.0 {
                    c.here.aim(1.0);
                }
            }
            if self.still {
                c.here.set(1.0);
            }
            if c.here.moving() {
                c.here.step(dt, if c.stands == Stands::Volume { &COMES_LOUD } else if c.turns { &NEXT_COMES } else if c.stands.small() { &WORD_COMES } else { &COME }, 0.004);
            }
        }
        for c in &mut self.old {
            c.here.step(dt, if c.turns { &LAST_GOES } else if c.stands.small() { &WORD_GOES } else { &GO }, 0.004);
        }
        self.grows = false;
        if let Some(c) = self.card.as_mut().filter(|c| c.stands.share().is_some()) {
            let was = c.grown.is();
            // (a flower goes at its own pace: her.rs)
            let (haste, last) = if self.her.flower().is_some() { (1.0, UNHURRIED) } else { (HASTE, HASTE) };
            match (self.blooms, c.stands.share()) {
                (Some(_), _) => _ = c.grown.step(1.0, dt * last),
                // (one that is far on when it comes is there soon)
                (None, Some(share)) => _ = c.grown.step(share, if share - c.grown.is() > BEHIND { dt * haste } else { dt }),
                _ => {}
            }
            // (a flower is drawn with each beat, not with every picture)
            self.grows = self.her.flower().is_none() && c.grown.is() - was > SLOW * dt;
        }
        if let Some((since, whole)) = self.blooms {
            let whole = whole.or(self.her.flower().unwrap_or_else(|| self.card.as_ref().is_some_and(|c| c.grown.is() > 0.985)).then_some(now));
            self.blooms = Some((since, whole));
            if self.builds().is_none() || whole.is_some_and(|t| now >= t + STANDS_WHOLE) || now > since + BLOOMS_AT_MOST {
                self.blooms = None;
                if self.liquid.isle.is() { self.liquid.isle.goes(false, 0.0, self.still) } else { self.next() }
            }
        }
        for (stands, grown) in std::iter::empty().chain(self.tiles.iter_mut().map(|t| (&t.stands, &mut t.grown))) {
            if let Some(share) = stands.share() {
                grown.step(share, dt);
            }
        }
        self.old.retain(|c| c.here.moving());
        let still = self.still;
        if self.lifts.is_some_and(|t| now >= t) {
            self.short_one_lifts();
        }
        if self.key.is_some_and(|k| now - k.1 > KEY_LOST) {
            self.lets_go_of_key();
        }
        self.slide(1);
        // (one that was thrown at its end is felt as it arrives)
        let felt = [&mut self.bright, &mut self.volume, &mut self.warm].into_iter().filter_map(|s| s.step(dt, still)).last();
        if let Some(kind) = felt {
            self.touch_signal(kind);
        }
        // (what holds the line stretches with it at its ends: they are one thing)
        self.liquid.leans = if self.card.as_ref().is_some_and(|c| c.stands == Stands::Volume) { self.volume.stretch() } else { [0.0; 2] };
        self.silent.1 = self.silent.0.moving();
        // (it follows the line's end, over the last of its way: what is set to the quietest there is has all of its waves)
        self.silent.0.aim(1.0 - (self.volume.shown() / QUIETEST).clamp(0.0, 1.0));
        if self.still {
            self.silent.0.set(self.silent.0.target);
        } else if self.silent.0.moving() {
            self.silent.0.step(dt, &SILENCES, 0.004);
        }
        if self.still {
            // (somebody who wants no movement: the eye says it)
            self.see.still();
        }
        if let Some(key) = self.see.step(now) {
            self.tell(&key, "landed");
        }
        self.pressing = self.touch.step_by(dt);
        if self.hold.is_some_and(|t| now >= t) {
            self.hold();
        }
        if self.warm_until.is_some_and(|t| now >= t) && self.finger.is_none() {
            self.warm_until = None;
            self.panel.cool();
        }
        if let Some((_, _, w)) = panel::warm_at(self) {
            self.warm.wide(w);
        }
        if self.tiles.iter().any(|t| t.kept.is_some_and(|t| now >= t + STAYS_NOW)) {
            self.drop_tile(".kept");
        }
        self.tiles_step(dt);
        if self.all.moving() {
            self.all.step(dt, &ALL_GOES, 0.004);
        }
        self.panel.ring.set(self.she_does());
        self.panel.step(dt, now);
        // (a word that flowed open is under the black by now, and is not there any more when that goes)
        if self.liquid.cloth.poured() && self.hers.is_some() && self.liquid.cloth.tip > 120.0 {
            self.liquid.set(liquid::REST);
            self.liquid.beside(None, true);
        }
        if self.her_page_in().is_some_and(|t| now >= t) && self.liquid.cloth.all() {
            self.reveals = Some(now);
        }
        if self.reveals.is_some_and(|t| now >= t + REVEALS) {
            self.liquid.cloth.goes(Stop::Up, 0.0, true);
            self.closed();
            self.all.set(0.0);
        }
        self.count();
        if self.ground_at.is_some_and(|t| now >= t) {
            self.ground_at = GROUNDS.get(self.grounds).map(|s| now + s);
            self.grounds += 1;
            self.ask_ground |= !self.resting();
        }
        if self.until.is_some_and(|u| now >= u) && self.finger.is_none() {
            self.over(false);
        }
        if let Some((_, key)) = self.late.take_if(|l| now >= l.0) {
            self.tell(&key, "key");
        }
    }

    /// The timer: at its end it calls, until somebody hears it.
    fn count(&mut self) {
        let Some(Lasting { say: Say { what: What::Timer { end_ms, .. }, .. }, .. }) = self.lasting.iter().find(|l| l.key == "timer") else { return };
        let left = *end_ms as i64 - violet::top::now_ms() as i64;
        if left > 0 {
            // (with the screen off the phone must stay awake for it: taken anew before it lapses)
            if self.now >= self.awake {
                self.awake = self.now + 240.0;
                self.sys("wakelock 1");
            }
            return;
        }
        match self.calls {
            None => {
                self.calls = Some((self.now + CALLS, self.now));
                if let Some(l) = self.lasting.iter_mut().find(|l| l.key == "timer") {
                    (l.small, l.away) = (false, false);
                    let say = l.say.clone();
                    if self.open {
                        self.panel.stale = true;
                    } else {
                        self.show("timer", Stands::Said(say));
                        self.until = None;
                    }
                }
            }
            Some((end, _)) if self.now >= end => self.end_timer(),
            Some((end, next)) if self.now >= next => {
                self.calls = Some((end, next + CALLS_EVERY));
                self.sys("sound alert");
                self.touch_signal("success");
                self.liquid.kick(260.0);
            }
            _ => {}
        }
    }

    /// The next frame is another one than this.
    pub fn moving(&self) -> bool {
        self.liquid.moving()
            || self.finds.moving()
            || self.power.as_ref().is_some_and(Power::moving)
            || self.arrange.moving() || self.arrange.page && self.arrange.seen.target == 0.0
            || self.thumb.moving()
            || self.beside.moving()
            || self.grows()
            || self.her.moving()
            || !self.old.is_empty()
            || self.card.as_ref().is_some_and(|c| c.here.moving() || c.wait > 0.0 || self.check_comes(c))
            || self.tiles.iter().any(|t| self.kept_comes(t.kept))
            || self.pressing
            || self.see.moving(self.now)
            || [&self.bright, &self.volume, &self.warm].iter().any(|s| s.moving())
            || self.silent.0.moving()
            || self.tiles.iter().any(|t| t.y.moving() || t.comes.moving())
            || self.thrown.as_ref().is_some_and(|t| t.y.moving())
            || (self.open || self.liquid.cloth.on()) && self.under.iter().any(Taken::animating)
            || self.panel.moving()
            || self.all.moving()
            || self.reveals.is_some()
    }

    /// How far the speaker is crossed out, and whether that is another picture than one frame ago.
    pub fn silent(&self) -> f32 {
        self.silent.0.value.clamp(0.0, 1.0)
    }
    pub fn silences(&self) -> bool {
        self.silent.1 || self.silent.0.moving()
    }
    /// A check is being drawn where Keep was; or behind a word that something is done.
    pub fn kept_comes(&self, kept: Option<f64>) -> bool {
        kept.is_some_and(|t| self.now - t < f64::from(card::KEPT_COMES) + 0.03)
    }
    pub fn check_comes(&self, c: &Card) -> bool {
        self.kept_comes(c.kept) || card::check_comes(&c.stands, self.now - c.since)
    }

    /// When something is to happen by itself.
    pub fn due(&self) -> Option<f64> {
        let timer = self.lasting.iter().find_map(|l| match l.say.what {
            What::Timer { end_ms, .. } => Some(self.now + (end_ms as i64 - violet::top::now_ms() as i64).max(0) as f64 / 1000.0),
            _ => None,
        });
        let timer = match self.calls {
            Some((_, next)) => Some(next),
            None => timer.map(|t| t.min(self.awake.max(self.now + 0.01))),
        };
        // (what the edge keeps sinks)
        let kept = self.under.iter().filter(|_| self.open).filter_map(Taken::due).min().map(|t| t.saturating_duration_since(self.begun).as_secs_f64());
        [self.until, self.beside.until, self.gathers, self.rests_at, self.finds.due(), self.power.as_ref().map(Power::due), self.arrange.due(), timer, self.ground_at.filter(|_| !self.resting()), self.hold, self.warm_until, self.her_page_in(), self.late.as_ref().map(|l| l.0), self.shows.and_then(|s| s.1), self.see.due(), self.talk_due(), self.tiles.iter().filter_map(|t| t.kept).map(|t| t + STAYS_NOW).reduce(f64::min), kept].into_iter().flatten().reduce(f64::min)
    }

    /// A timer and work that goes on, for the first drawing of everything (main.rs `warm`).
    pub fn say_for_warmth(&mut self) {
        self.say("timer", Say::timer(1_234));
        self.say("work", Say::note("Installing", "Building").share(34, "Installing").sign("ring:build"));
    }

    pub fn seen(&self) -> bool {
        self.seen
    }
    /// The next frame is not to be waited for: something moves or is held, or there is a question that the next pass asks. (It
    /// went to sleep on that question: over a light page it stayed the grey of the dark one before.)
    pub fn busy(&self) -> bool {
        self.moving() || self.held() || self.ask_ground
    }
    /// Nothing but the drop at rest.
    pub fn resting(&self) -> bool {
        self.card.is_none() && !self.thumb.on() && !self.beside.is() && !self.liquid.isle.is() && !self.her.is() && self.old.is_empty() && !self.open && !self.liquid.cloth.on() && self.finger.is_none() && !self.moving() && !self.see.alive()
    }
    pub fn held(&self) -> bool {
        self.finger.is_some() || self.thumb.held()
    }
    /// All there is to see is black and her ring: a word of hers flows open.
    pub fn pours(&self) -> bool {
        self.liquid.cloth.poured()
    }
    /// How far all of it is down, 0 to 1: how far the rest of the screen steps back.
    pub fn depth(&self) -> f32 {
        self.liquid.cloth.depth() * self.finds.soft()
    }
    /// A finger is on the edge, or has pulled something out of it: it may go over the page.
    pub fn pulls(&self) -> bool {
        self.liquid.cloth.on() || self.finger.as_ref().is_some_and(|f| f.on == On::Edge)
    }
    /// How much there is of what stands in it, and as clear is that (cloth.rs `clear`).
    pub fn stands(&self) -> f32 {
        self.liquid.cloth.clear() * self.all.value.clamp(0.0, 1.0) * self.finds.gives()
    }
    /// How much of anything black that is larger than what stands there at rest is out of the glass's edges by now, 0 to 1: the control center in all its forms, a card, the island opened, the volume beside its keys, and her body at the
    /// thumb, each by the very measure it comes and goes with. (A word at the camera and her drop at the foot are small, and nothing.)
    pub fn out_there(&self) -> f32 {
        let l = &self.liquid;
        let pulled = if l.cloth.on() { smoothstep(20.0, 150.0, l.cloth.tip) } else { 0.0 };
        let card = smoothstep(card::BEAD + 1.0, card::BEAD + 44.0, l.h.value);
        [pulled, card, l.isle.at(), self.beside.out(), self.thumb.out()].into_iter().fold(0.0, f32::max).clamp(0.0, 1.0)
    }
    /// Where a finger is the edge's own, in device pixels. (On her drop at the foot too: `Thumb::grip`.)
    pub fn grip(&self) -> [i32; 4] {
        if self.thumb.on() {
            return [0, 0, 720, 1600];
        }
        if self.liquid.isle.takes_all() {
            return [0, 0, 720, 1600];
        } else if self.liquid.isle.is() {
            return self.liquid.isle.grip();
        }
        // (for as long as it is there, and that is short)
        if self.beside.there() {
            return self.beside.grip();
        }
        match &self.card {
            None => [0; 4],
            Some(c) => {
                let s = self.size_of(&c.stands);
                // (a bead is small: a finger finds it from a little beside and below, too)
                let (more, deep) = if c.stands.small() { (12.0, 14.0) } else { (0.0, 8.0) };
                let right = self.liquid.drop().map_or(s.x + s.w, |(x, r)| x + r);
                [((s.x - s.w - more).max(0.0) * 2.0) as i32, 0, ((right + more).min(360.0) * 2.0) as i32, ((s.h + deep) * 2.0) as i32]
            }
        }
    }
}

/// What "Dim" leaves of the light.
pub const DIM: i32 = 20;

/// What an application plays: `PATH 1|0 TITLE<TAB>LINE` (runtime/open/topedge.rs `playing`).
fn played(words: &str) -> Option<Say> {
    let mut w = words.splitn(3, ' ');
    let (path, on, text) = (w.next().filter(|p| p.starts_with('/'))?, w.next()?, w.next()?);
    let (title, line) = text.split_once('\t').unwrap_or((text, ""));
    Some(Say::music(title, line, on == "1").sign(&format!("app:{}", path.rsplit('/').next()?)).opens(path))
}

/// The application a kept notification is of (its key is `.note PATH N`).
fn note_app(key: &str) -> &str {
    key.strip_prefix(".note ").and_then(|r| r.split(' ').next()).unwrap_or("")
}

/// Does the same thing look like another one now: then the old goes and the new comes. (A number that only counts on does not.)
fn change_shows(a: &Stands, b: &Stands) -> bool {
    let say = |s: &Stands| match s {
        Stands::Said(s) | Stands::Small(s) => Some(s.clone()),
        _ => None,
    };
    match (say(a).map(|s| s.what), say(b).map(|s| s.what)) {
        (Some(What::Word { word: x, .. }), Some(What::Word { word: y, .. })) => x != y,
        (Some(What::Ask { title: x, .. }), Some(What::Ask { title: y, .. })) => x != y,
        (Some(What::Try { title: x, .. }), Some(What::Try { title: y, .. })) => x != y,
        (Some(What::Note { title: x, .. }), Some(What::Note { title: y, .. })) => x != y,
        (Some(What::Music { title: x, .. }), Some(What::Music { title: y, .. })) => x != y,
        (Some(x), Some(y)) => std::mem::discriminant(&x) != std::mem::discriminant(&y),
        _ => true,
    }
}
