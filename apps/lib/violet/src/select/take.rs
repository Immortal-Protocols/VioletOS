//! What a finger does with the texts of a page, and what of them is taken. The time, the places and the clipboard are given, so all of it is
//! tested on the Mac. How it looks is in draw.rs.
use super::{caret, letters, lines::{Kind, Rule, Text}};
use crate::{
    clip,
    faceplate::{self as fp, carried::Mask, glass, spring::{spring, Motion}, tokens::Spring, touch::Touch, Typography},
    keyboard::{Key, Keyboard},
    Color,
};
use std::{ops::Range, time::{Duration, Instant}};

/// A finger that stays this long takes hold (seconds). A second tap is one within `TWICE` and `BESIDE` points of the first; one that stays
/// shows its letter after `STAYS`. A touch that goes further than `SLOP` is a scroll.
const HOLD: f32 = 0.40;
const TWICE: f32 = 0.34;
const BESIDE: f32 = 24.0;
const STAYS: f32 = 0.17;
const SLOP: f32 = 8.0;
/// A tap that only brings the words waits so long, from when it came down: it may be the first of two.
const WAITS: f32 = 0.28;
/// What grows by words goes on by letters once the finger rested this long.
const REST: f32 = 0.32;
/// A finger this near to the head of an end has it (52 across, as wherever a finger can touch something), and one this near to its stem; the caret, so far to the side and up or down.
const REACH: f32 = 26.0;
const REACH_STEM: f32 = 24.0;
const CARET: (f32, f32) = (18.0, 22.0);
/// Another line is meant only so much of a line beyond the edge of the one the finger was in: it never flickers between two.
const STICKS: f32 = 0.22;
/// Near an edge of what can be seen the text runs on: from here on, and so many times as fast as the finger is far in.
const EDGE: f32 = 26.0;
const RUNS: f32 = 9.0;
/// The space bar: the caret goes as far as the finger does, for so many points; and from there on so many times as far, so a thumb reaches the other end of a line. Up and down it goes so many times as far all the way. (28 December, the owner: "when I
/// press the space bar and then want to move, like on Apple iOS, to move between the letters". Until then it sprang from letter to letter, 1.9 times as far as the finger.)
const LEADS: (f32, f32) = (36.0, 1.8);
const LEADS_UP: f32 = 1.4;
/// A thumb that goes across goes in a bow: another line is meant only so much of one beyond the half of the way to it, and what it goes beyond the first or the last one is forgiven for so many points.
const LEAD_STICKS: f32 = 0.35;
const LEAD_BOW: f32 = 14.0;
fn leads(by: f32) -> f32 {
    by + by.signum() * (by.abs() - LEADS.0).max(0.0) * (LEADS.1 - 1.0)
}
/// A caret a finger has let go of is at its letter in so long.
const FALLS: Spring = spring(0.16, 1.0);
/// Two keys typed one after the other are taken back together, unless so much time lies between them.
const PAUSE: f32 = 1.2;
const KEPT: usize = 40;

/// The film under the letters: how far it goes beyond them.
pub(super) const OUT: f32 = 1.5;
/// The head of a handle, and how far beyond the line its middle is.
pub(super) const HEAD: f32 = 5.0;
pub(super) const OFF: f32 = 4.5;

/// What is taken gets its light where it lies, in a tenth of a second, and loses it as fast. Under a finger its end goes from letter to letter.
const COMES: Spring = spring(0.11, 1.0);
const FLOWS: Spring = spring(0.13, 1.0);
/// The menu comes `AFTER` the finger has left what it took, in 0.14 s, and goes in 0.09. The lens grows in 0.16 and goes in as much, and is where the finger is: never more than a picture behind it.
const AFTER: Duration = Duration::from_millis(120);
const MENU: Spring = spring(0.15, 1.0);
const MENU_GOES: Spring = spring(0.10, 1.0);
const LENS: Spring = spring(0.18, 1.0);
/// The magnifier rises out of the caret in 20 pictures and is back in it after 10; and it has a little weight: it is some 10 points behind a fast finger.
const LOUPE: Spring = spring(0.33, 1.0);
const LOUPE_GOES: Spring = spring(0.16, 1.0);
/// And the menu waits until so little of it is left.
const CLEARED: f32 = 0.06;
const WEIGHT: Spring = spring(0.13, 1.0);
/// A finger is fast at so many points a second.
const FAST: f32 = 1100.0;
const FOLLOWS: Spring = spring(0.06, 1.0);
/// The lens waits until so little of the menu is left: one at a time stands there.
const ROOM: f32 = 0.35;
/// A light runs through what was copied in this time (seconds), and as it leaves that is let go of.
const LIGHT: f32 = 0.35;
const LETS_GO: f32 = 0.27;

/// What came of a touch.
#[derive(Clone, Debug, PartialEq)]
pub enum Did {
    /// It had nothing to do with a text: the application's own.
    Not,
    /// It is done; the application has nothing to do.
    Yes,
    /// What was taken is let go of. The touch may still be the application's: it can have a key there.
    Gone,
    /// One writes there now: the caret (the end of what is taken) is at this place, and the keyboard has to be up.
    Caret(usize),
    /// `with` takes the place of `from..to` (`Did::put` does it).
    Put { from: usize, to: usize, with: String },
    /// It can be pasted from now on.
    Copied,
    /// It could not be copied: too long, or the application may not.
    Lost,
    /// Violet is asked about this.
    Violet(String),
}
impl Did {
    /// What it changes of the text it belongs to. False: nothing.
    pub fn put(&self, text: &mut String) -> bool {
        let Did::Put { from, to, with } = self else { return false };
        let there = *from <= *to && text.get(*from..*to).is_some();
        if there {
            text.replace_range(*from..*to, with);
        }
        there
    }
}

impl Did {
    /// What is the same in every application: Violet comes, with the words in her field, to be asked about them; and that something could not be copied is said at the top edge. (What was copied says
    /// so itself: a light runs through it, and one thing answers. 27 December, late.)
    pub fn told(&self) {
        use crate::top::{self, Say, With};
        match self {
            Did::Lost => {
                top::say("copied", &Say::word("Not copied", With::Nothing).stays(2));
            }
            Did::Violet(words) => {
                if let Err(e) = fp::ask_agent(&format!("“{}” ", words.split_whitespace().collect::<Vec<_>>().join(" "))) {
                    println!("select: Violet was not asked: {e}");
                }
            }
            _ => {}
        }
    }
}

thread_local!(static AT_HOME: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) });
/// An application that may not use the phone's clipboard (one that was built for the phone, or whose manifest does not name `.clip`) can
/// neither write nor read it: what is copied there stays with it, and can be pasted there.
fn copy_or_keep(text: &str, copy: impl Fn(&str) -> Result<(), clip::Not>, paste: impl Fn() -> Option<String>) -> Result<(), clip::Not> {
    match copy(text) {
        Err(clip::Not::Kept) if paste().is_none() => {
            AT_HOME.set(Some(text.into()));
            Ok(())
        }
        done => done,
    }
}

/// A word of the menu.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Word {
    Copy,
    Cut,
    Paste,
    /// The word at the caret.
    Select,
    All,
    Undo,
    /// Her ring.
    Violet,
}
impl Word {
    pub fn says(self) -> &'static str {
        match self {
            Word::Copy => "Copy",
            Word::Cut => "Cut",
            Word::Paste => "Paste",
            Word::Select => "Select",
            Word::All => "Select all",
            Word::Undo => "Undo",
            Word::Violet => "",
        }
    }
}

/// The text that is in hand, and what of it: `a` stays where it is, `b` is the end that moves, and the caret where both are one.
#[derive(Clone, Copy, Debug)]
struct On {
    id: u64,
    a: usize,
    b: usize,
    writes: bool,
    /// The text as it was then, and what of it was taken.
    print: u64,
    part: u64,
}
/// What a finger is at.
#[derive(Clone, Debug)]
enum Hand {
    /// None is down, or it is the application's.
    No,
    /// It came down on a text, and nobody knows yet what it wants. `near`: how far the caret is from it, if it came down beside that.
    Tap { id: u64, at: usize, since: Instant, near: Option<(f32, f32)> },
    /// Beside all texts while something is taken.
    Beside,
    /// It has the end `b`, which stands this far from it.
    End { off: (f32, f32), line: usize, moved: bool },
    /// What is taken grows from `first` by words, or by paragraphs, or by letters once it rested.
    Words { first: Range<usize>, whole: bool, fine: bool, since: Instant, rested: Instant },
    /// It leads the caret, which stands this far from it.
    Caret { off: (f32, f32), line: usize },
    /// The space bar leads it, from this place on the glass (the upper edge of its line); and the line it is in by now.
    Lead { from: (f32, f32), line: usize },
    Menu(Option<usize>),
}

/// A line something is taken of: which, and from where to where along it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Row {
    pub line: usize,
    pub l: Motion,
    pub r: Motion,
}
/// An end of what is taken: where it stands (along its line, and how far that is under the first one), and whether it is in sight.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct End {
    pub x: Motion,
    pub y: Motion,
    pub seen: bool,
}
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Caret {
    /// Where it is, and since when it is still.
    pub own: caret::Caret,
    pub there: Motion,
    /// How much of it was drawn last.
    pub drawn: f32,
    /// Where its line begins on the glass.
    pub left: f32,
}
/// The caret while a finger leads it, and until it is at its letter again: anywhere, as the finger is. (Where it would fall to, a pale one stands meanwhile: that is `Caret`.) A place on the glass: its middle, and the upper edge of the line it would be in.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Free {
    pub on: bool,
    pub x: Motion,
    pub y: Motion,
}
impl Free {
    fn goes(&mut self, (x, y): (f32, f32), from: (f32, f32), now: Instant) {
        if !std::mem::replace(&mut self.on, true) {
            self.x.set(from.0);
            self.y.set(from.1);
        }
        go(&mut self.x, x, now);
        go(&mut self.y, y, now);
    }
}
/// The letter over the finger.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Letter {
    pub x: Motion,
    pub y: Motion,
    pub line: usize,
    pub there: Motion,
    /// The middle of the magnifier, on the glass; how far that is from the caret under it; and how much a fast finger draws it out (0 to 1).
    pub glass: Motion,
    off: f32,
    pub fast: f32,
}
pub(super) struct Menu {
    /// Each word, where its field begins, and how wide that is: it ends in the middle between two of them. And each as it is drawn.
    pub words: Vec<(Word, f32, f32)>,
    pub prints: Vec<Mask>,
    pub wide: f32,
    /// How much of it is there, and how large it is.
    pub there: Motion,
    pub size: f32,
    pub touch: Touch<usize>,
    pub place: super::draw::Place,
}
/// How the text was before something was done to it.
struct Was {
    text: String,
    a: usize,
    b: usize,
    how: How,
    at: Instant,
    /// And how after it.
    print: u64,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum How {
    Typed,
    Erased,
    Other,
}

/// What a step brought.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Step {
    /// Something of it moves: the next frame is another one.
    pub moves: bool,
    /// The finger that is down has just become its own: the application lets go of what it held for it.
    pub took: bool,
}

/// What is taken on a page, and the finger that does it. A page has one of these, however many texts are on it.
pub struct Take {
    /// Her ring stands in the menu, for what is taken.
    pub violet: bool,
    /// The menu stands between these heights: under what floats at the page's head, over what floats at its foot (the keyboard).
    pub room: (f32, f32),
    /// The page's own colour, where that is another than white or black: the menu is black on a light one, and a step lighter than that on a dark one.
    pub page: Option<Color>,
    on: Option<On>,
    /// The text whose places what is still to be seen stands on.
    shows: Option<u64>,
    hand: Hand,
    from: (f32, f32),
    at: (f32, f32),
    far: f32,
    last: Option<(Instant, (f32, f32), usize, u64)>,
    rule: Rule,
    /// Something was taken or let go since the last step (`typed`: the text is another one).
    stale: bool,
    typed: bool,
    /// The words were set anew.
    set: bool,
    pub(super) rows: Vec<Row>,
    pub(super) ends: [End; 2],
    pub(super) fill: Motion,
    pub(super) caret: Caret,
    pub(super) free: Free,
    pub(super) letter: Letter,
    pub(super) menu: Option<Menu>,
    /// The one that goes.
    pub(super) gone: Option<Menu>,
    /// Since when a light runs through what was copied: it is let go of already, and is still seen.
    answers: Option<Instant>,
    /// The page under what one sees through.
    pub(super) under: glass::Under,
    /// The menu comes then.
    comes: Option<Instant>,
    /// Between which heights the text in hand can be seen, if it is one that can run on.
    edge: Option<[f32; 2]>,
    /// The lines of it that can be seen, or nearly (from here to there).
    near: Range<usize>,
    past: Vec<Was>,
    /// The text its places belong to, and its print.
    kept: (u64, String),
    /// The moment of the last step: what is drawn is drawn as it is then.
    now: Option<Instant>,
    paste: fn() -> Option<String>,
    copy: fn(&str) -> Result<(), clip::Not>,
}
impl Default for Take {
    fn default() -> Take {
        Take {
            violet: true,
            room: (92.0, 792.0),
            page: None,
            on: None,
            shows: None,
            hand: Hand::No,
            from: (0.0, 0.0),
            at: (0.0, 0.0),
            far: 0.0,
            last: None,
            rule: Rule::default(),
            stale: false,
            typed: false,
            set: false,
            rows: Vec::new(),
            ends: Default::default(),
            fill: Motion::at(0.0),
            caret: Caret::default(),
            free: Free::default(),
            letter: Letter::default(),
            menu: None,
            gone: None,
            answers: None,
            under: glass::Under::default(),
            comes: None,
            edge: None,
            near: 0..0,
            past: Vec::new(),
            kept: (0, String::new()),
            now: None,
            paste: || clip::paste().or_else(|| AT_HOME.with_borrow(Clone::clone)),
            copy: |text| copy_or_keep(text, clip::keep, clip::paste),
        }
    }
}

fn print(text: &str) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    text.hash(&mut h);
    h.finish()
}
fn since(at: Instant, now: Instant) -> f32 {
    now.saturating_duration_since(at).as_secs_f32()
}
/// The phone is told to keep still (Settings, Reduce motion): everything is where it belongs at once.
pub(super) fn still() -> bool {
    #[cfg(test)]
    if STILL.get() {
        return true;
    }
    fp::look().is("reduce", "on")
}
// (the look is one for all the tests at once: one that wants only this does not dress the others)
#[cfg(test)]
thread_local!(pub(super) static STILL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
/// Of a long text in one line an end of what is taken can be out of sight: then no handle says it is where the letters begin that one sees, and no finger has it there.
fn in_sight(t: &Text, line: usize, at: usize) -> bool {
    !t.one || t.lines.get(line).is_some_and(|l| (l.from..=l.to).contains(&at))
}
fn felt() {
    fp::feel::haptic("tick");
}
/// An end of what is taken, or the caret, went from one place to another: that is felt where it passes the edge of a word, not at every letter.
fn passes(text: &str, from: usize, to: usize) {
    if letters::passes(text, from, to) {
        felt();
    }
}
fn go(m: &mut Motion, to: f32, now: Instant) {
    if still() { m.set(to) } else { m.aim_at(to, now) }
}

#[cfg(test)]
impl Take {
    /// With another clipboard than the phone's.
    pub fn with(paste: fn() -> Option<String>, copy: fn(&str) -> Result<(), clip::Not>) -> Take {
        Take { paste, copy, ..Take::default() }
    }
    /// How many lines were measured so far.
    pub fn measured(&self) -> usize {
        self.rule.1
    }
    /// The caret stands still since then.
    pub fn caret_still(&mut self, at: Instant) {
        self.caret.own.still(at);
    }
}

impl Take {
    // ------------------------------------------------------------ what is taken

    /// Something is taken, not only a caret.
    pub fn any(&self) -> bool {
        self.on.is_some_and(|o| o.a != o.b)
    }
    /// Which text, and what of it: of the caret an empty part.
    pub fn taken(&self) -> Option<(u64, Range<usize>)> {
        self.on.map(|o| (o.id, o.a.min(o.b)..o.a.max(o.b)))
    }
    fn part_of(&self, id: u64) -> Option<Range<usize>> {
        self.taken().filter(|t| t.0 == id).map(|t| t.1)
    }
    /// Where the end that moves is, or the caret: an application whose field shows only some of its lines has that one in sight.
    pub fn at(&self, id: u64) -> Option<usize> {
        self.on.filter(|o| o.id == id).map(|o| o.b)
    }
    /// Where a word of the menu stands, its middle (for a test, and for whoever touches the glass for its owner).
    pub fn word_at(&self, word: Word) -> Option<(f32, f32)> {
        let m = self.menu.as_ref()?;
        m.words.iter().position(|w| w.0 == word).map(|n| m.middle(n))
    }
    /// Where the finger is that is down, or was last.
    pub(super) fn finger(&self) -> (f32, f32) {
        self.at
    }
    /// The finger that is down is its own: nothing else has it.
    pub fn has_finger(&self) -> bool {
        !matches!(self.hand, Hand::No | Hand::Tap { .. } | Hand::Beside | Hand::Lead { .. })
    }
    /// The space bar leads the caret.
    pub fn leads(&self) -> bool {
        matches!(self.hand, Hand::Lead { .. })
    }
    /// An application that draws its caret itself leaves it out: something of that text is taken, or a finger leads it.
    pub fn draws_caret(&self, id: u64) -> bool {
        self.on.is_some_and(|o| o.id == id && (o.a != o.b || self.led() || self.free.on || self.letter.there.value > 0.02))
    }
    /// Where one writes in a text of this name: behind what is taken, or at its end if nobody was in it.
    pub fn caret_in(&self, id: u64, text: &str) -> usize {
        self.on.filter(|o| o.id == id).map_or(text.len(), |o| if o.print == print(text) { letters::place(text, o.a.max(o.b)) } else { self.carried(&o, text) })
    }
    /// The application gave the text back as another one (its answer came late, it took out what may not be in it): the caret stays between the letters it stood between, as far as they are there.
    fn carried(&self, o: &On, text: &str) -> usize {
        let (was, at) = (&self.kept.1, o.a.max(o.b));
        if self.kept.0 != o.print || at >= was.len() {
            return text.len();
        }
        let same = was.bytes().zip(text.bytes()).take_while(|(a, b)| a == b).count();
        let most = was.len().min(text.len()) - same;
        let after = was.bytes().rev().zip(text.bytes().rev()).take(most).take_while(|(a, b)| a == b).count();
        let to = if same + after == 0 {
            text.len()
        } else if at <= same {
            at
        } else {
            // (what is changed was before it, or round it: it stands behind that)
            text.len() - after.min(was.len() - at)
        };
        letters::place(text, to)
    }
    fn keeps(&mut self, print: u64, text: &str) {
        if self.kept.0 != print {
            self.kept = (print, text.into());
        }
    }
    /// What stands before the caret: what the keyboard weighs a touch by.
    pub fn before<'t>(&self, id: u64, text: &'t str) -> &'t str {
        let part = self.part_of(id).filter(|p| !p.is_empty() && self.on.is_some_and(|o| o.print == print(text)));
        &text[..part.map_or_else(|| self.caret_in(id, text), |p| letters::place(text, p.start))]
    }

    /// Take this part of a text, as two taps do. Without a menu; `menu` brings it.
    pub fn take(&mut self, t: &Text, part: Range<usize>) {
        self.set(t, letters::place(t.text, part.start), letters::place(t.text, part.end));
        self.hide();
    }
    /// The words for what is taken come.
    pub fn menu(&mut self, now: Instant) {
        self.comes = Some(now);
    }
    /// What is taken stands where it stands, at once: the first picture of a page has it.
    pub fn at_once(&mut self, f: &Typography, texts: &[Text], now: Instant) {
        self.stale = true;
        self.step(f, texts, now);
        for m in [&mut self.fill, &mut self.caret.there] {
            m.set(m.target);
        }
        for m in self.rows.iter_mut().flat_map(|r| [&mut r.l, &mut r.r]).chain(self.ends.iter_mut().flat_map(|e| [&mut e.x, &mut e.y])) {
            m.set(m.target);
        }
    }
    /// The text is another one to it than in the step before (one writes in it now, or not any more).
    pub fn anew(&mut self) {
        self.stale = true;
    }
    /// The words stand in other places than in the picture before: everything that belongs to them is there at once, in this one.
    pub fn set_anew(&mut self) {
        (self.stale, self.set) = (true, true);
    }
    /// Something lies over the page beside the caret.
    pub fn open(&self) -> bool {
        self.any() || self.menu.is_some() || self.gone.is_some() || self.fill.value > 0.0 || self.letter.there.value > 0.0
    }
    /// Let go of it. (The page scrolled away, or something else has the owner's eye.)
    pub fn let_go(&mut self) {
        self.hand = Hand::No;
        self.hide();
        if let Some(o) = &mut self.on {
            o.a = o.b;
            if !o.writes {
                self.on = None;
            }
        }
        self.stale = true;
    }
    /// The finger was taken away without being lifted: what is taken stays.
    pub fn cancel(&mut self) {
        self.menu_up();
        self.hand = Hand::No;
        self.stale = true;
    }
    /// Another page: nothing of it is there any more.
    pub fn clear(&mut self) {
        let was = std::mem::take(self);
        *self = Take { violet: was.violet, room: was.room, page: was.page, paste: was.paste, copy: was.copy, under: was.under, ..Take::default() };
        self.under.gone();
    }

    fn set(&mut self, t: &Text, a: usize, b: usize) {
        if self.on.is_none_or(|o| o.id != t.id) {
            self.past.clear();
        }
        let print = print(t.text);
        self.on = Some(On { id: t.id, a, b, writes: t.writes(), print, part: 0 });
        if t.writes() {
            self.keeps(print, t.text);
        }
        self.stale = true;
    }
    fn hide(&mut self) {
        self.comes = None;
        if let Some(menu) = self.menu.take() {
            self.gone = Some(menu);
        }
    }
    /// The light has run through what was copied, or something comes that does not wait for it: that is let go of.
    fn hush(&mut self) {
        if self.answers.take().is_some() {
            self.stale = true;
        }
    }

    /// The page is another one by now, or its text is: what was taken of it is still that, or it is let go of.
    fn sync(&mut self, texts: &[Text]) {
        let Some(on) = self.on else { return };
        let Some(t) = texts.iter().find(|t| t.id == on.id) else {
            // (it is not on the page: nothing of it can be seen any more)
            (self.on, self.shows) = (None, None);
            self.rows.clear();
            (self.menu, self.gone, self.comes, self.answers) = (None, None, None, None);
            if !matches!(self.hand, Hand::Tap { .. }) {
                self.hand = Hand::No;
            }
            return;
        };
        let now = print(t.text);
        let to = if on.print == now { 0 } else { t.caret.unwrap_or_else(|| self.carried(&on, t.text)) };
        if t.writes() && on.print != now {
            self.keeps(now, t.text);
        }
        let on = self.on.as_mut().unwrap();
        if on.print != now {
            // (somebody else changed it. Of an answer that grows, what is taken stays)
            let grown = !t.writes() && t.text.get(on.a.min(on.b)..on.a.max(on.b)).is_some_and(|part| print(part) == on.part);
            if !grown {
                (on.a, on.b) = (to, to);
                self.past.clear();
                self.menu = None;
                if !matches!(self.hand, Hand::Menu(_)) {
                    self.hand = Hand::No;
                }
            }
            on.print = now;
            (self.stale, self.typed) = (true, true);
        }
        if let Some(at) = t.caret.filter(|_| on.a == on.b && !matches!(self.hand, Hand::Caret { .. } | Hand::Lead { .. })) {
            let at = letters::place(t.text, at);
            if on.a != at {
                (on.a, on.b) = (at, at);
                self.stale = true;
            }
        }
        let most = t.text.len();
        if on.a.max(on.b) > most {
            (on.a, on.b) = (on.a.min(most), on.b.min(most));
        }
    }

    // ------------------------------------------------------------ where a finger is

    /// The place a finger means: in the line it was in as long as it is not well beyond it.
    fn means(&mut self, f: &Typography, t: &Text, x: f32, y: f32, line: Option<usize>) -> (usize, usize) {
        let same = line.filter(|&n| t.lines.get(n).is_some_and(|l| (l.y + t.high() / 2.0 - y).abs() < t.high() * (0.5 + STICKS)));
        let n = same.unwrap_or_else(|| t.line_at(y));
        let left = t.lines.get(n).map_or(0.0, |l| l.x);
        (self.rule.near(f, t, n, x - left), n)
    }
    /// It is on this text, or right beside it.
    fn on_text(t: &Text, x: f32, y: f32) -> bool {
        let (Some(first), Some(last)) = (t.lines.first(), t.lines.last()) else { return false };
        let [l, top, r, foot] = t.seen;
        let room = if t.writes() { 16.0 } else { 4.0 };
        let left = t.lines.iter().map(|l| l.x).fold(f32::MAX, f32::min);
        y > (first.y - room).max(top - room) && y < (last.y + t.high() + room).min(foot + room) && x > (left - 16.0).max(l - 16.0) && x < r + 16.0
    }
    /// Where the lower and the upper end stand: the line, and how far along it.
    pub(super) fn ends_at(&mut self, f: &Typography, t: &Text) -> [(usize, f32); 2] {
        let part = self.part_of(t.id).unwrap_or(0..0);
        let (a, b) = (t.line_of(part.start, false), t.line_of(part.end, true));
        [(a, self.rule.x(f, t, a, part.start)), (b, self.rule.x(f, t, b, part.end))]
    }
    /// The end a finger at (x, y) has hold of, and how far that stands from it: the letter's place, in the middle of its line.
    fn end_at(&mut self, f: &Typography, t: &Text, x: f32, y: f32) -> Option<(usize, (f32, f32), usize)> {
        let (h, part) = (t.high(), self.part_of(t.id).unwrap_or(0..0));
        let mut best: Option<(usize, (f32, f32), usize, f32)> = None;
        for (n, (line, along)) in self.ends_at(f, t).into_iter().enumerate() {
            let seen = |l: &&super::Line| l.y + h > t.seen[1] - OFF && l.y < t.seen[3] + OFF && in_sight(t, line, [part.start, part.end][n]);
            let Some(l) = t.lines.get(line).filter(seen) else { continue };
            let (ex, top) = (l.x + along, l.y);
            let (up, down) = if n == 0 { (top - OFF - HEAD, top + h) } else { (top, top + h + OFF + HEAD) };
            let head = (x - ex).hypot(y - if n == 0 { top - OFF } else { top + h + OFF });
            let stem = ((x - ex) * 1.2).hypot((up - y).max(y - down).max(0.0));
            if (head < REACH || stem < REACH_STEM) && best.is_none_or(|b| head < b.3) {
                best = Some((n, (ex - x, top + h / 2.0 - y), line, head));
            }
        }
        best.map(|b| (b.0, b.1, b.2))
    }
    /// How far the caret is from a finger that came down beside it.
    fn caret_near(&mut self, f: &Typography, t: &Text, x: f32, y: f32) -> Option<(f32, f32)> {
        let o = self.on.filter(|o| o.id == t.id && o.a == o.b && t.awake())?;
        let n = t.line_of(o.b, false);
        let l = *t.lines.get(n)?;
        let (dx, dy) = (l.x + self.rule.x(f, t, n, o.b) - x, l.y + t.high() / 2.0 - y);
        (dx.abs() < CARET.0 && dy.abs() < CARET.1).then_some((dx, dy))
    }

    // ------------------------------------------------------------ a finger

    /// A finger came down. True: it is its own, from here to where it lifts, and the application does nothing with it.
    pub fn down(&mut self, f: &Typography, texts: &[Text], x: f32, y: f32, now: Instant) -> bool {
        self.sync(texts);
        self.hush();
        (self.from, self.at, self.far, self.hand) = ((x, y), (x, y), 0.0, Hand::No);
        let on = self.on.and_then(|o| texts.iter().find(|t| t.id == o.id));
        // the words over everything
        if let Some((menu, hit)) = self.menu.as_mut().and_then(|m| m.at(x, y).map(|hit| (m, hit))) {
            if let Some(n) = hit {
                menu.touch.down(n);
                fp::feel::haptic("press");
            }
            self.hand = Hand::Menu(hit);
            return true;
        }
        // (a tap soon after another in the same place counts with it, also where an end of what that took is near)
        let text = texts.iter().rev().find(|t| Take::on_text(t, x, y));
        let taps = text.map_or(1, |t| self.last.filter(|l| l.3 == t.id && since(l.0, now) < TWICE && (l.1.0 - x).hypot(l.1.1 - y) < BESIDE).map_or(1, |l| l.2 + 1));
        // an end of what is taken
        if let Some(t) = on.filter(|_| self.any() && taps == 1) {
            if let Some((n, off, line)) = self.end_at(f, t, x, y) {
                self.last = text.map(|t| (now, (x, y), 1, t.id));
                let part = self.part_of(t.id).unwrap_or(0..0);
                let o = self.on.as_mut().unwrap();
                (o.a, o.b) = if n == 0 { (part.end, part.start) } else { (part.start, part.end) };
                self.hand = Hand::End { off, line, moved: false };
                self.stale = true;
                return true;
            }
        }
        let Some(t) = text else {
            self.last = None;
            if self.any() {
                self.hand = Hand::Beside;
            }
            return false;
        };
        self.last = Some((now, (x, y), taps, t.id));
        let (at, line) = self.means(f, t, x, y, None);
        if taps > 1 && !t.text.is_empty() {
            // two taps take the word, three the paragraph
            self.hide();
            let first = self.grain(f, t, (at, line), x, taps > 2);
            self.set(t, first.start, first.end);
            self.hand = Hand::Words { first, whole: taps > 2, fine: false, since: now, rested: now };
            felt();
            return true;
        }
        self.comes = None;
        let near = self.caret_near(f, t, x, y);
        self.hand = Hand::Tap { id: t.id, at, since: now, near };
        false
    }
    /// The word under a finger that means the place `at` in `line`, or its paragraph: that of the letter it is on, and between words the
    /// nearer one. Of a password everything.
    fn grain(&mut self, f: &Typography, t: &Text, (at, line): (usize, usize), x: f32, whole: bool) -> Range<usize> {
        match (t.kind, whole) {
            (Kind::Secret, _) => 0..t.text.len(),
            (_, true) => letters::paragraph(t.text, at),
            _ => {
                let along = x - t.lines.get(line).map_or(0.0, |l| l.x);
                let on = letters::meant(t.text, self.rule.letter(f, t, line, along));
                letters::word_on(t.text, on).unwrap_or_else(|| letters::word(t.text, at))
            }
        }
    }

    /// It moved. True: it is its own (from now on, if it was not yet: the application lets go of what it held for it).
    pub fn moved(&mut self, f: &Typography, texts: &[Text], x: f32, y: f32, now: Instant) -> bool {
        self.sync(texts);
        self.at = (x, y);
        self.far = self.far.max((x - self.from.0).hypot(y - self.from.1));
        let on = self.on.and_then(|o| texts.iter().find(|t| t.id == o.id));
        match self.hand.clone() {
            // (the finger on the space bar is the keyboard's)
            Hand::No | Hand::Lead { .. } => return false,
            Hand::Beside => {
                if self.far > SLOP {
                    self.hand = Hand::No;
                }
                return false;
            }
            Hand::Tap { near: Some(off), .. } if self.far > 3.0 && on.is_some() => {
                // (the caret is in the hand as soon as it moves)
                self.hide();
                self.hand = Hand::Caret { off, line: usize::MAX };
                return self.moved(f, texts, x, y, now);
            }
            Hand::Tap { .. } => {
                if self.far > SLOP {
                    self.hand = Hand::No;
                }
                return false;
            }
            Hand::Menu(hit) => {
                if let Some(m) = &mut self.menu {
                    match (m.at(x, y) == Some(hit), m.touch.held().is_some()) {
                        (false, true) => m.touch.leave(),
                        (true, false) if hit.is_some() => m.touch.back(),
                        _ => {}
                    }
                }
            }
            Hand::End { off, line, moved } => {
                let Some(t) = on else { return true };
                if !moved && self.far < 2.0 {
                    return true;
                }
                self.hide();
                // (one that is pulled is no tap that counts)
                self.last = None;
                let (at, line) = self.means(f, t, x + off.0, y + off.1, Some(line));
                self.hand = Hand::End { off, line, moved: true };
                let o = self.on.as_mut().unwrap();
                // (never nothing between the two ends: at the other one it waits a letter beside it, and goes on beyond it)
                let at = if at != o.a { at } else if o.b > o.a { letters::next(t.text, o.a) } else { letters::prev(t.text, o.a) };
                if at != o.b {
                    if (o.b < o.a) != (at < o.a) {
                        // (the one in the hand is the other end now: its head goes over to the other side of the line)
                        self.ends.swap(0, 1);
                    }
                    passes(t.text, o.b, at);
                    o.b = at;
                }
                self.stale = true;
            }
            Hand::Words { first, whole, fine, since: from, .. } => {
                let Some(t) = on else { return true };
                if self.far > 4.0 {
                    let line = self.on.map(|o| t.line_of(o.b, o.b > o.a));
                    let (at, line) = self.means(f, t, x, y, line);
                    let there = if fine { at..at } else { self.grain(f, t, (at, line), x, whole) };
                    let o = self.on.as_mut().unwrap();
                    let was = (o.a, o.b);
                    (o.a, o.b) = if there.start < first.start || fine && at == first.start { (first.end, there.start) } else { (first.start, if fine { there.end } else { there.end.max(first.end) }) };
                    if was != (o.a, o.b) {
                        felt();
                    }
                    self.hand = Hand::Words { first, whole, fine, since: from, rested: now };
                    self.stale = true;
                }
            }
            Hand::Caret { off, line } => {
                let Some(t) = on else { return true };
                let (at, line) = self.means(f, t, x + off.0, y + off.1, Some(line));
                self.hand = Hand::Caret { off, line };
                // (it goes along its line as the finger does, and from line to line)
                self.flies(t, (x + off.0, t.lines.get(line).map_or(y, |l| l.y)), now);
                self.lands(at);
            }
        }
        true
    }
    /// The place it would fall to is another letter's: that is felt, at each of them.
    fn lands(&mut self, at: usize) {
        if let Some(o) = &mut self.on {
            if (o.a, o.b) != (at, at) {
                felt();
                (o.a, o.b) = (at, at);
            }
            self.stale = true;
        }
    }
    /// Where the caret stands on the glass by its letter: its middle, and the upper edge of its line.
    fn caret_place(&self, t: &Text) -> (f32, f32) {
        t.lines.get(self.caret.own.line()).map_or((0.0, 0.0), |l| (l.x + self.caret.own.to(), l.y))
    }
    /// The caret goes to this place of the glass with the finger, as far as the text has room for it. Where that is.
    fn flies(&mut self, t: &Text, (x, y): (f32, f32), now: Instant) -> (f32, f32) {
        let (Some(first), Some(last)) = (t.lines.first(), t.lines.last()) else { return (x, y) };
        let left = t.lines.iter().map(|l| l.x).fold(f32::MAX, f32::min).max(t.seen[0]);
        // (a text that can run on under it is as high as what is seen of it)
        let (top, foot) = (first.y.max(t.seen[1]), last.y.min(t.seen[3] - t.high()));
        let to = (x.clamp(left, (t.seen[2] - 4.0).max(left)), y.clamp(top, foot.max(top)));
        self.free.goes(to, self.caret_place(t), now);
        to
    }

    /// It lifted: what came of it.
    pub fn up(&mut self, f: &Typography, texts: &[Text], now: Instant) -> Did {
        self.sync(texts);
        if matches!(self.hand, Hand::Lead { .. }) {
            return Did::Not;
        }
        let on = self.on.and_then(|o| texts.iter().find(|t| t.id == o.id));
        let hand = std::mem::replace(&mut self.hand, Hand::No);
        self.stale = true;
        match hand {
            Hand::No | Hand::Lead { .. } => Did::Not,
            Hand::Beside => {
                self.let_go();
                Did::Gone
            }
            Hand::Menu(hit) => {
                let held = self.menu.as_ref().and_then(|m| m.touch.held().copied());
                self.menu_up();
                let word = hit.filter(|h| Some(*h) == held).and_then(|n| self.menu.as_ref()?.words.get(n).map(|w| w.0));
                match (word, on) {
                    (Some(word), Some(t)) => self.does(word, t, now),
                    _ => Did::Yes,
                }
            }
            Hand::End { moved, .. } => {
                // (one that is only touched brings the words, or lets them go)
                if moved || self.menu.is_none() { self.comes = Some(now + AFTER) } else { self.hide() }
                self.write()
            }
            Hand::Words { .. } | Hand::Caret { .. } => {
                self.comes = Some(now + AFTER);
                self.write()
            }
            Hand::Tap { id, at, near, since } => {
                let Some(t) = texts.iter().find(|t| t.id == id) else { return Did::Not };
                let part = self.part_of(id);
                if part.as_ref().is_some_and(|p| !p.is_empty()) && self.over(f, t) {
                    // on what is taken: its words go, or come back
                    if self.menu.is_some() { self.hide() } else { self.comes = Some(since + Duration::from_secs_f32(WAITS)) }
                    return Did::Yes;
                }
                if !t.writes() {
                    return if self.any() {
                        self.let_go();
                        Did::Gone
                    } else {
                        Did::Not
                    };
                }
                let to = if t.kind == Kind::Secret { t.text.len() } else { letters::landing(t.text, at) };
                let there = t.awake() && part.as_ref().is_some_and(|p| *p == (to..to));
                if near.is_some() || there {
                    // at the caret: the words for it
                    if self.menu.is_some() { self.hide() } else { self.comes = Some(since + Duration::from_secs_f32(WAITS)) }
                    return Did::Yes;
                }
                self.hide();
                self.set(t, to, to);
                Did::Caret(to)
            }
        }
    }
    /// One writes in the text that is in hand: there.
    fn write(&self) -> Did {
        self.on.filter(|o| o.writes).map_or(Did::Yes, |o| Did::Caret(o.a.max(o.b)))
    }
    fn menu_up(&mut self) {
        if let Some(m) = &mut self.menu {
            m.touch.up();
        }
    }
    /// The finger came down on a line of what is taken, between its two ends.
    fn over(&mut self, f: &Typography, t: &Text) -> bool {
        let (x, y) = self.from;
        self.want(f, t).into_iter().any(|(n, l, r)| t.lines.get(n).is_some_and(|q| y >= q.y && y < q.y + t.high() && x >= q.x + l - 4.0 && x <= q.x + r + 4.0))
    }

    // ------------------------------------------------------------ the words

    /// The words there are for what is taken, or for the caret.
    pub fn words(&self, t: &Text) -> Vec<Word> {
        let Some(part) = self.part_of(t.id) else { return Vec::new() };
        let (some, secret, writes) = (!part.is_empty(), t.kind.is_secret(), t.writes());
        let all = part == (0..t.text.len());
        let undo = self.past.last().is_some_and(|w| w.print == print(t.text));
        [
            (Word::Copy, some && !secret),
            (Word::Cut, some && writes && !secret),
            (Word::Paste, writes && (self.paste)().is_some()),
            (Word::Select, !some && t.kind != Kind::Secret && !t.text.is_empty()),
            (Word::All, !all && t.kind != Kind::Secret && !t.text.is_empty()),
            (Word::Undo, !some && writes && undo),
            (Word::Violet, some && !secret && self.violet && t.ring && !t.text[part.clone()].trim().is_empty()),
        ].into_iter().filter(|w| w.1).map(|w| w.0).collect()
    }
    fn does(&mut self, word: Word, t: &Text, now: Instant) -> Did {
        let Some(part) = self.part_of(t.id) else { return Did::Yes };
        self.hide();
        match word {
            Word::Copy | Word::Cut if t.kind.is_secret() => Did::Yes,
            Word::Copy | Word::Cut => {
                if (self.copy)(&t.text[part.clone()]).is_err() {
                    return Did::Lost;
                }
                if word == Word::Cut {
                    let part = with_its_space(t.text, part);
                    return self.puts(t, part, String::new(), How::Other, now);
                }
                // (what was copied is let go of; where one writes the caret stands behind it. It is seen as long as the light runs through it)
                self.let_go();
                fp::feel::haptic("tick");
                self.answers = Some(now);
                Did::Copied
            }
            Word::Paste => {
                let Some(with) = (self.paste)() else { return Did::Yes };
                let with = if t.one { with.split_whitespace().collect::<Vec<_>>().join(" ") } else { with.replace('\r', "") };
                let (l, r) = if t.kind.is_secret() { (false, false) } else { letters::room(&t.text[..part.start], &with, &t.text[part.end..]) };
                let with = format!("{}{with}{}", if l { " " } else { "" }, if r { " " } else { "" });
                // (as much of it as there is room for)
                let most = t.most.saturating_sub(t.text.len() - part.len());
                let fits = if with.len() > most { letters::place(&with, most) } else { with.len() };
                self.puts(t, part, with[..fits].to_string(), How::Other, now)
            }
            Word::Select => {
                let w = letters::word(t.text, part.start);
                self.set(t, w.start, w.end);
                self.comes = Some(now + AFTER);
                self.write()
            }
            Word::All => {
                self.set(t, 0, t.text.len());
                self.comes = Some(now + AFTER);
                self.write()
            }
            Word::Undo => {
                let Some(was) = self.past.pop() else { return Did::Yes };
                let print = print(&was.text);
                self.on = Some(On { id: t.id, a: was.a, b: was.b, writes: true, print, part: 0 });
                self.keeps(print, &was.text);
                self.typed = true;
                // (what was done before it can be taken back, too)
                Did::Put { from: 0, to: t.text.len(), with: was.text }
            }
            Word::Violet => {
                let said = t.text[part].trim().to_string();
                self.let_go();
                Did::Violet(said)
            }
        }
    }
    fn puts(&mut self, t: &Text, part: Range<usize>, with: String, how: How, now: Instant) -> Did {
        let mut after = t.text.to_string();
        after.replace_range(part.clone(), &with);
        self.note(t.text, how, now);
        let at = part.start + with.len();
        let print = print(&after);
        self.on = Some(On { id: t.id, a: at, b: at, writes: true, print, part: 0 });
        self.keeps(print, &after);
        self.typed = true;
        if let Some(was) = self.past.last_mut() {
            was.print = print;
        }
        Did::Put { from: part.start, to: part.end, with }
    }
    /// So it was before `how`: that can be taken back.
    fn note(&mut self, text: &str, how: How, now: Instant) {
        let (a, b) = self.on.map_or((text.len(), text.len()), |o| (o.a, o.b));
        if self.past.last().is_some_and(|w| w.print != print(text)) {
            self.past.clear();
        }
        if let Some(w) = self.past.last_mut().filter(|w| w.how == how && how != How::Other && since(w.at, now) < PAUSE) {
            w.at = now;
            return;
        }
        if self.past.len() >= KEPT {
            self.past.remove(0);
        }
        self.past.push(Was { text: text.into(), a, b, how, at: now, print: 0 });
    }

    // ------------------------------------------------------------ the keyboard

    /// A key for the text `id`, at the caret: what is taken makes room for it. Returns false for a key that changed nothing, as
    /// `Keyboard::press` does.
    pub fn press(&mut self, id: u64, keys: &mut Keyboard, key: Key, text: &mut String, most: usize) -> bool {
        let at = self.caret_in(id, text);
        let mut after = text.split_off(at);
        let did = self.press_parts(id, keys, key, text, &mut after, most);
        text.push_str(&after);
        did
    }
    /// The same for an application that keeps what stands before the caret apart from what stands after it.
    pub fn press_parts(&mut self, id: u64, keys: &mut Keyboard, key: Key, before: &mut String, after: &mut String, most: usize) -> bool {
        let now = Instant::now();
        let whole = format!("{before}{after}");
        if self.on.is_none_or(|o| o.id != id || o.print != print(&whole)) {
            self.on = Some(On { id, a: before.len(), b: before.len(), writes: true, print: print(&whole), part: 0 });
            self.past.clear();
        }
        // (a page of the keyboard's own, and what it looks for there, is nothing to the text)
        if matches!(key, Key::Go | Key::Shift | Key::Page(_)) || keys.emoji_open() && !matches!(key, Key::Emoji(_)) {
            return keys.press(key, before, most.saturating_sub(after.len()));
        }
        let part = self.part_of(id).unwrap_or(before.len()..before.len());
        let erases = matches!(key, Key::Back | Key::BackWord);
        let how = if erases { How::Erased } else { How::Typed };
        self.note(&whole, if part.is_empty() { how } else { How::Other }, now);
        let did = if part.is_empty() {
            // (delete takes a letter whole, also one the font has no picture for; and right after the keyboard wrote another word than what was typed it brings that back)
            if key == Key::Back && !keys.brings_back(before) {
                let from = letters::prev(before, before.len());
                let had = from < before.len();
                keys.press(key, &mut "x".to_string(), most);
                before.truncate(from);
                had
            } else {
                keys.press(key, before, most.saturating_sub(after.len()))
            }
        } else {
            let part = if erases { with_its_space(&whole, part) } else { part };
            *before = whole[..part.start].into();
            *after = whole[part.end..].into();
            // (the key's own part of it is only its capital)
            let typed = if erases { keys.press(key, &mut "x".to_string(), most) } else { keys.press(key, before, most.saturating_sub(after.len())) };
            erases || typed || before.len() + after.len() < whole.len()
        };
        let whole = format!("{before}{after}");
        let print = print(&whole);
        self.on = Some(On { id, a: before.len(), b: before.len(), writes: true, print, part: 0 });
        self.keeps(print, &whole);
        if did {
            if let Some(was) = self.past.last_mut() {
                was.print = print;
            }
        } else if self.past.last().is_some_and(|w| w.print == 0) {
            self.past.pop();
        }
        self.hide();
        (self.stale, self.typed) = (true, true);
        did
    }
    /// The space bar is held and leads the caret in the text `id` (`Keyboard::lead`): `by` is how far that finger went. None: it is over, or
    /// was never there. Where the caret is.
    pub fn lead(&mut self, f: &Typography, texts: &[Text], id: u64, by: Option<(f32, f32)>, now: Instant) -> Option<usize> {
        self.sync(texts);
        let t = texts.iter().find(|t| t.id == id)?;
        let Some((dx, dy)) = by else {
            if matches!(self.hand, Hand::Lead { .. }) {
                self.hand = Hand::No;
                self.stale = true;
            }
            return None;
        };
        if !matches!(self.hand, Hand::Lead { .. }) {
            self.hide();
            let at = self.on.filter(|o| o.id == t.id).map_or(t.caret.unwrap_or(t.text.len()), |o| o.b);
            self.set(t, at, at);
            // (it leaves the place it stands at)
            let (line, x) = self.caret_stands(f, t, at);
            self.caret.own.stands(x, line, now);
            self.free.on = false;
            self.hand = Hand::Lead { from: self.caret_place(t), line };
            fp::feel::haptic("press");
        }
        let Hand::Lead { from, line } = self.hand else { return None };
        // (a thumb that only rests there means the letter the caret stands at)
        if (dx, dy) == (0.0, 0.0) && !self.free.on {
            return self.at(id);
        }
        let to = (from.0 + leads(dx), from.1 + dy * LEADS_UP);
        let there = self.flies(t, to, now);
        // (at an edge it waits, and comes back with the finger: not only when that is back where it left it)
        let beyond = there.1 - to.1;
        let from = (from.0 + there.0 - to.0, from.1 + beyond.signum() * (beyond.abs() - LEAD_BOW).max(0.0));
        let middle = there.1 + t.high() / 2.0;
        let line = Some(line).filter(|&n| t.lines.get(n).is_some_and(|l| (l.y - there.1).abs() < t.high() * (0.5 + LEAD_STICKS))).unwrap_or_else(|| t.line_at(middle));
        let at = self.rule.near(f, t, line, there.0 - t.lines.get(line).map_or(0.0, |l| l.x));
        self.hand = Hand::Lead { from, line };
        self.at = (there.0, middle);
        self.lands(at);
        Some(at)
    }

    // ------------------------------------------------------------ time

    /// How long until it has something to do by itself: a finger that stays, words that come. None: only a finger wakes it.
    pub fn due(&self, now: Instant) -> Option<Duration> {
        let at = |from: Instant, s: f32| (from + Duration::from_secs_f32(s)).saturating_duration_since(now);
        let hand = match &self.hand {
            Hand::Tap { since, .. } => Some(at(*since, HOLD)),
            Hand::Words { since, .. } if self.letter.there.target < 0.5 => Some(at(*since, STAYS)),
            _ if self.runs() != 0.0 => Some(crate::frame::due()),
            _ => None,
        };
        let comes = self.comes.map(|c| c.saturating_duration_since(now));
        hand.into_iter().chain(comes).chain(self.moving().then(crate::frame::due)).min()
    }
    /// Something of it is on its way.
    pub fn moving(&self) -> bool {
        self.stale
            || self.rows.iter().any(|r| r.l.moving() || r.r.moving())
            || self.ends.iter().any(|e| e.x.moving() || e.y.moving())
            || self.caret.own.moving()
            || self.free.on && !self.led()
            || self.free.x.moving()
            || self.free.y.moving()
            || [&self.fill, &self.caret.there, &self.letter.x, &self.letter.y, &self.letter.there, &self.letter.glass].iter().any(|m| m.moving())
            || self.menu.as_ref().is_some_and(|m| m.there.moving() || m.touch.alive().next().is_some())
            || self.letter.fast > 0.0
            || self.gone.is_some()
            || self.answers.is_some()
    }
    /// How fast the text has to run under the finger, points a second: it is at an edge of what can be seen. More than nothing: what is
    /// further down comes up. The application moves its list and calls `again`.
    pub fn runs(&self) -> f32 {
        self.edge.map_or(0.0, |[top, foot]| {
            let y = self.at.1;
            let held = match self.hand {
                Hand::End { moved, .. } => moved,
                Hand::Words { .. } | Hand::Caret { .. } => self.far > 4.0,
                Hand::Lead { .. } => true,
                _ => false,
            };
            if !held { 0.0 } else if y > foot - EDGE { ((y - foot + EDGE) * RUNS).min(720.0) } else if y < top + EDGE { ((y - top - EDGE) * RUNS).max(-720.0) } else { 0.0 }
        })
    }
    /// The text has moved under the finger that is down.
    pub fn again(&mut self, f: &Typography, texts: &[Text], now: Instant) {
        if self.has_finger() {
            self.moved(f, texts, self.at.0, self.at.1, now);
        }
    }

    /// One frame further: once before each frame that is drawn, with the texts as they will stand in it.
    pub fn step(&mut self, f: &Typography, texts: &[Text], now: Instant) -> Step {
        let dt = self.now.replace(now).map_or(0.0, |was| since(was, now)).min(0.05);
        self.sync(texts);
        let mut out = Step::default();
        // ---- a finger that stays
        if let Hand::Tap { id, at, since: from, .. } = self.hand {
            if since(from, now) >= HOLD {
                if let Some(t) = texts.iter().find(|t| t.id == id) {
                    self.hide();
                    self.last = None;
                    out.took = true;
                    let (x, y) = self.at;
                    let line = t.line_at(y);
                    if matches!(t.kind, Kind::Write | Kind::Shown) && !t.text.is_empty() {
                        self.set(t, at, at);
                        self.hand = Hand::Caret { off: (0.0, 0.0), line };
                        fp::feel::haptic("press");
                    } else if !t.text.is_empty() {
                        let first = self.grain(f, t, (at, line), x, false);
                        self.set(t, first.start, first.end);
                        // (its letter is over it at once)
                        self.hand = Hand::Words { first, whole: false, fine: false, since: from, rested: now };
                        fp::feel::haptic("press");
                    } else {
                        self.set(t, 0, 0);
                        self.hand = Hand::No;
                        self.comes = Some(now);
                    }
                }
            }
        }
        if let Hand::Words { rested, fine, .. } = &mut self.hand {
            *fine |= self.far > 4.0 && since(*rested, now) >= REST;
        }
        let on = self.on.and_then(|o| texts.iter().find(|t| t.id == o.id));
        self.edge = on.filter(|t| t.lines.len() > 1).map(|t| [t.seen[1], t.seen[3]]);
        // ---- the words
        if self.comes.is_some_and(|at| now >= at) && self.letter.there.value < CLEARED {
            self.comes = None;
            if let Some(t) = on {
                let words = self.words(t);
                if self.menu.as_ref().is_none_or(|m| !m.words.iter().map(|w| w.0).eq(words.iter().copied())) {
                    self.hide();
                    if !words.is_empty() {
                        let mut menu = Menu::new(f, &words);
                        menu.place = self.stands(f, t, menu.wide);
                        go(&mut menu.there, 1.0, now);
                        self.menu = Some(menu);
                    }
                }
            }
        }
        // (what comes to rest in this frame is drawn in it, where it stands from then on; and what is gone, once without it)
        let was = self.moving();
        // ---- what can be seen of it goes to where it is
        let shows = on.or_else(|| texts.iter().find(|t| Some(t.id) == self.shows));
        // (the page scrolled: other lines of what is taken can be seen now)
        let near = shows.map_or(0..0, Take::near);
        self.stale |= std::mem::replace(&mut self.near, near.clone()) != near && self.any();
        // (what was copied stands until the light leaves it)
        let stands = shows.is_some() && self.answers.is_some_and(|at| since(at, now) < LETS_GO);
        if let Some(t) = shows {
            if let Some(o) = self.on.as_mut().filter(|o| self.stale && o.id == t.id && !o.writes) {
                o.part = t.text.get(o.a.min(o.b)..o.a.max(o.b)).map_or(0, print);
            }
            if self.stale && !stands {
                self.flow(f, t, now);
            }
            self.letter(f, t, now);
        }
        (self.stale, self.typed, self.set) = (stands, false, false);
        if let Some(t) = shows {
            self.places(f, t, now);
        }
        for m in self.rows.iter_mut().flat_map(|r| [&mut r.l, &mut r.r]).chain(self.ends.iter_mut().flat_map(|e| [&mut e.x, &mut e.y])).chain([&mut self.letter.y]) {
            m.advance(now, &FLOWS, 0.02);
        }
        self.fill.advance(now, &COMES, 0.004);
        self.caret.own.step(now);
        self.caret.there.advance(now, &COMES, 0.004);
        // (a caret nobody leads any more falls to its letter)
        if self.free.on && !self.led() {
            if let Some((x, y)) = shows.map(|t| self.caret_place(t)) {
                go(&mut self.free.x, x, now);
                go(&mut self.free.y, y, now);
            }
        }
        let how = if self.led() { &FOLLOWS } else { &FALLS };
        self.free.x.advance(now, how, 0.02);
        self.free.y.advance(now, how, 0.02);
        self.letter.x.advance(now, &FOLLOWS, 0.02);
        self.letter.glass.advance(now, &WEIGHT, 0.02);
        let there = self.letter.there.value;
        if self.led() {
            self.letter.off = (self.letter.glass.value - self.free.x.value) / there.max(0.05);
        } else if let Some(t) = shows.filter(|t| self.free.on && there > 0.0 && !t.lines.is_empty()) {
            // (the magnifier goes back into the caret, and hangs on that as it falls to its letter: it goes neither into the place the finger left nor ahead of the caret or after it)
            self.letter.line = self.caret.own.line().min(t.lines.len() - 1);
            self.letter.x.set(self.free.x.value - t.lines[self.letter.line].x);
            self.letter.y.set(self.free.y.value - t.lines[0].y);
            self.letter.glass.set(self.free.x.value + self.letter.off * there);
        }
        let fast = fp::branch::smooth(0.0, 1.0, self.letter.glass.velocity.abs() / FAST);
        self.letter.fast += (fast - self.letter.fast) * (1.0 - (-dt / 0.045).exp());
        // (it is itself again to the last pixel, and that is drawn: `moving`)
        if fast == 0.0 && self.letter.fast < 0.002 {
            self.letter.fast = 0.0;
        }
        self.free.on &= self.led() || self.free.x.moving() || self.free.y.moving();
        let plain = fp::look().is("lens", "letter");
        self.letter.there.advance(now, if plain { &LENS } else if self.letter.there.target > 0.5 { &LOUPE } else { &LOUPE_GOES }, 0.004);
        if let Some(m) = &mut self.menu {
            m.there.advance(now, &MENU, 0.002);
            m.grows();
            m.touch.step(now);
        }
        if let Some(m) = &mut self.gone {
            go(&mut m.there, 0.0, now);
            m.there.advance(now, &MENU_GOES, 0.02);
            m.touch.up();
            m.touch.step(now);
        }
        self.gone.take_if(|m| m.there.value <= 0.0);
        self.answers.take_if(|at| since(*at, now) >= LIGHT);
        // (all of it is gone: nothing holds on to that text)
        if self.on.is_none() && !self.moving() {
            self.shows = None;
            self.rows.clear();
        }
        out.moves = was || self.moving();
        out
    }

    /// The moment that is drawn.
    pub(super) fn moment(&self) -> Instant {
        self.now.unwrap_or_else(crate::frame::time)
    }
    /// How far the light has run through what was copied, 0 to 1.
    pub(super) fn answered(&self) -> Option<f32> {
        self.answers.zip(self.now).map(|(at, now)| since(at, now) / LIGHT).filter(|k| *k < 1.0 && !still())
    }
    /// The menu stands where it belongs with the text as it is in this picture. Is that another place all at once, it goes, and comes there.
    pub(super) fn places(&mut self, f: &Typography, t: &Text, now: Instant) {
        if let Some((m, l)) = self.gone.as_mut().zip(t.lines.first()) {
            m.place.along((l.x, l.y));
        }
        let Some(wide) = self.menu.as_ref().map(|m| m.wide) else { return };
        let place = self.stands(f, t, wide);
        let menu = self.menu.as_mut().unwrap();
        if menu.place.leaps(&place) {
            self.hide();
            self.comes = Some(now + AFTER);
        } else {
            menu.place = place;
        }
    }
    pub(super) fn shown<'t, 'a>(&self, texts: &'t [Text<'a>]) -> Option<&'t Text<'a>> {
        texts.iter().find(|t| Some(t.id) == self.shows)
    }
    /// A finger leads the caret.
    pub(super) fn led(&self) -> bool {
        matches!(self.hand, Hand::Caret { .. } | Hand::Lead { .. })
    }
    /// How much of the caret is there now: it goes and comes, and stands still under a finger.
    pub(super) fn seen(&self) -> f32 {
        if self.led() || self.free.on { 1.0 } else { self.caret.own.there(self.moment()) }
    }
    /// How long until the caret is another picture, as it goes and comes. None: there is none, or it stands.
    pub fn blinks(&self, now: Instant) -> Option<Duration> {
        if self.led() || self.free.on || self.caret.there.value <= 0.0 { None } else { self.caret.own.due(now) }
    }
    /// The line the caret is in, and how far along it.
    pub(super) fn caret_at(&mut self, f: &Typography, t: &Text) -> (usize, f32) {
        let at = self.part_of(t.id).map_or(t.text.len(), |p| p.end);
        let n = t.line_of(at, false);
        (n, self.rule.x(f, t, n, at))
    }
    /// The lines of a text that can be seen, and two more at either end.
    fn near(t: &Text) -> Range<usize> {
        let far = 2.0 * t.high();
        t.lines.partition_point(|l| l.y + t.high() < t.seen[1] - far)..t.lines.partition_point(|l| l.y <= t.seen[3] + far)
    }
    /// The lines something is taken of, as far as they can be seen: from where to where along each.
    pub(super) fn want(&mut self, f: &Typography, t: &Text) -> Vec<(usize, f32, f32)> {
        let Some(part) = self.part_of(t.id).filter(|p| !p.is_empty()) else { return Vec::new() };
        let (a, b, near) = (t.line_of(part.start, false), t.line_of(part.end, true), Take::near(t));
        let mut out = Vec::new();
        for n in a.max(near.start)..(b + 1).min(near.end) {
            let from = if n == a { self.rule.x(f, t, n, part.start) } else { 0.0 };
            // (the space a line ends with is not seen)
            let steps = self.rule.steps(f, t, n);
            let space = t.text[t.part(n)].ends_with(' ');
            let (empty, end) = (steps.len() < 2, steps[steps.len().saturating_sub(1 + usize::from(space))].1);
            // (nor is an empty one: each paragraph lies under a piece of its own)
            if !empty {
                let to = if n == b { self.rule.x(f, t, n, part.end) } else { end.max(from) };
                out.push((n, from - OUT, to + OUT));
            }
        }
        // (where there is nothing else it shows that it is there)
        if out.is_empty() {
            out.push((a, -OUT, 6.0 + OUT));
        }
        out
    }

    /// Everything that shows what is taken goes to where that is now. Under a finger it goes there from where it was; anything else is there, and only gets its light.
    fn flow(&mut self, f: &Typography, t: &Text, now: Instant) {
        let want = self.want(f, t);
        if self.shows != Some(t.id) {
            self.shows = Some(t.id);
            self.rows.clear();
            self.fill.set(0.0);
            self.caret.there.set(0.0);
        }
        if want.is_empty() {
            // (what was cut, or typed over, is gone: other words stand there now)
            if self.typed { self.fill.set(0.0) } else { go(&mut self.fill, 0.0, now) }
        } else {
            if self.fill.target < 0.5 {
                self.fill.set(0.0);
                self.rows.clear();
            }
            let pulled = self.has_finger() && !self.rows.is_empty();
            // (one that is on its way there already goes on)
            let to = |m: &mut Motion, v: f32| if pulled { go(m, v, now) } else if m.target != v { m.set(v) };
            let (low, high) = (self.rows.iter().map(|r| r.line).min().unwrap_or(0), self.rows.iter().map(|r| r.line).max().unwrap_or(0));
            self.rows.retain(|r| want.iter().any(|w| w.0 == r.line));
            for &(line, l, r) in &want {
                let n = self.rows.iter().position(|q| q.line == line).unwrap_or_else(|| {
                    // (a line it goes on to grows out of the side it comes from)
                    let from = if pulled && line < low { (r, r) } else if pulled && line > high { (l, l) } else { (l, r) };
                    self.rows.push(Row { line, l: Motion::at(from.0), r: Motion::at(from.1) });
                    self.rows.len() - 1
                });
                to(&mut self.rows[n].l, l);
                to(&mut self.rows[n].r, r);
            }
            self.rows.sort_by_key(|r| r.line);
            let (part, first) = (self.part_of(t.id).unwrap_or(0..0), t.lines.first().map_or(0.0, |l| l.y));
            for (n, (line, x)) in self.ends_at(f, t).into_iter().enumerate() {
                let (y, e) = (t.lines[line].y - first, &mut self.ends[n]);
                to(&mut e.x, x);
                to(&mut e.y, y);
                e.seen = in_sight(t, line, [part.start, part.end][n]);
            }
            go(&mut self.fill, 1.0, now);
        }
        // ---- the caret
        let led = self.led();
        let on = self.on.filter(|o| o.id == t.id && o.a == o.b && t.writes() && (t.awake() || led));
        let there = on.is_some_and(|_| t.caret.is_none() || led);
        if let Some(o) = on {
            let (line, x) = self.caret_stands(f, t, o.b);
            // (a line that ends at the right begins further left with every letter: the caret stays where it is)
            let left = t.lines.get(line).map_or(0.0, |l| l.x);
            let shift = std::mem::replace(&mut self.caret.left, left) - left;
            let (own, comes) = (&mut self.caret.own, self.caret.there.target < 0.5);
            if shift != 0.0 {
                own.shifts(shift);
            }
            // (what is typed has it behind it at once, and what is set anew where that is now; led by a finger or by a tap it glides)
            if comes || self.typed || self.set { own.stands(x, line, now) } else { own.goes(x, line, now) }
            if comes || led || self.typed {
                own.still(now);
            }
        }
        // (behind what was put in it stands at once)
        if there && self.typed { self.caret.there.set(1.0) } else { go(&mut self.caret.there, if there { 1.0 } else { 0.0 }, now) }
    }

    /// The line the place `at` is in, and how far along it the caret stands there: between two letters in the middle; clear of the first and of the last one, and of a hint.
    fn caret_stands(&mut self, f: &Typography, t: &Text, at: usize) -> (usize, f32) {
        let line = t.line_of(at, false);
        let (part, x) = (t.part(line), self.rule.x(f, t, line, at));
        if t.text.is_empty() && t.hint {
            return (line, -caret::BEFORE);
        }
        let beside = |r: Range<usize>| t.text.get(r).unwrap_or("");
        let (before, after) = (beside(part.start..at).chars().next_back(), beside(at..part.end).chars().next());
        // (of a password it is a dot on either side)
        (line, x + if t.kind == Kind::Secret { caret::clear(before.map(|_| '.'), after.map(|_| '.')) } else { caret::clear(before, after) })
    }

    /// The letter stands over what moves: the end, the caret, or the finger that takes words.
    fn letter(&mut self, f: &Typography, t: &Text, now: Instant) {
        // (a finger that only rests on the space bar has not moved it yet)
        let flies = if self.free.on { (self.free.x.target, self.free.y.target) } else { self.caret_place(t) };
        let place = self.on.filter(|o| o.id == t.id).and_then(|o| {
            let along = |line: usize, x: f32| Some((line, x - t.lines.get(line)?.x));
            match &self.hand {
                Hand::End { moved: true, .. } => {
                    let line = t.line_of(o.b, o.b > o.a);
                    Some((line, self.rule.x(f, t, line, o.b)))
                }
                Hand::Words { since: from, .. } if since(*from, now) >= STAYS => along(t.line_of(o.b, o.b > o.a), self.at.0),
                Hand::Caret { line, .. } | Hand::Lead { line, .. } => along(*line, flies.0),
                _ => None,
            }
        });
        let Some((line, x)) = place.filter(|p| p.0 < t.lines.len()) else {
            return go(&mut self.letter.there, 0.0, now);
        };
        // (a caret is anywhere, beyond the end of its line too; what is taken ends where the letters do)
        let end = if self.led() { f32::MAX } else { self.rule.steps(f, t, line).last().map_or(0.0, |s| s.1) };
        let top = if self.leads() { flies.1 } else { t.lines[line].y };
        let (x, y) = (x.clamp(0.0, end), top - t.lines[0].y);
        if self.letter.there.target < 0.5 {
            self.letter.x.set(x);
            self.letter.y.set(y);
            self.letter.glass.set(t.lines[line].x + x);
        }
        self.letter.line = line;
        go(&mut self.letter.x, x, now);
        go(&mut self.letter.glass, t.lines[line].x + x, now);
        go(&mut self.letter.y, y, now);
        if self.gone.as_ref().is_none_or(|m| m.there.value < ROOM) {
            go(&mut self.letter.there, 1.0, now);
        }
    }
}

/// A word that goes takes the space beside it along: "a red car" without "red" is "a car".
fn with_its_space(text: &str, part: Range<usize>) -> Range<usize> {
    let (l, own, r) = (&text[..part.start], &text[part.clone()], &text[part.end..]);
    let word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    if !word(own.chars().next()) || !word(own.chars().next_back()) {
        return part;
    }
    if r.starts_with(' ') && (l.is_empty() || l.ends_with([' ', '\n'])) {
        part.start..part.end + 1
    } else if l.ends_with(' ') && (r.is_empty() || r.starts_with(['.', ',', ';', ':', '!', '?', '\n', ')'])) {
        part.start - 1..part.end
    } else {
        part
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clip::Not;

    #[test]
    fn without_the_phones_clipboard_what_is_copied_stays_in_the_application() {
        let stays = || AT_HOME.with_borrow(Clone::clone);
        assert_eq!((copy_or_keep("tide", |_| Ok(()), || None), stays()), (Ok(()), None), "the phone has it");
        assert_eq!((copy_or_keep("tide", |_| Err(Not::Kept), || Some("old".into())), stays()), (Err(Not::Kept), None), "there is one, and it is full: that is said");
        assert_eq!((copy_or_keep("tide", |_| Err(Not::Kept), || None), stays()), (Ok(()), Some("tide".into())));
    }
}
