//! What one writes in: a search, a name, a password, or several lines (`wrap`, `lines`). The application keeps its text and draws its page as ever; the field in it is
//! drawn with `words` and `hint`, which say where that stands and show the part of a long text one writes in. The caret, what is taken and its menu are laid over the page
//! when it is drawn (`Field::around`). A whole application with one:
//!
//! ```no_run
//! use std::time::{Duration, Instant};
//! use violet::{device::*, faceplate::{Style, Typography}, keyboard::{self, Keyboard}, select::{hint, words, Field}, Fonts, Rect, Screen};
//!
//! const BODY: Style = Style { mono: false, size: 16.0, line: 24.0, weight: 400, tracking_em: -0.006, uppercase: false };
//! const MOST: usize = 200; // bytes
//!
//! fn main() {
//!     let mut screen = Screen::open().unwrap();
//!     let (mut c, events) = (screen.canvas(), violet::events().unwrap());
//!     let (f, fonts) = (Typography::load(), Fonts::load());
//!     let (mut text, mut keys, field) = (String::new(), Keyboard::default().leading(), Field::new(MOST).without_ring());
//!     keys.stand();
//!     let (mut draw, mut on_keys) = (true, false);
//!     loop {
//!         // a key that is held, and what moves by itself
//!         let (typed, again) = keys.tick();
//!         draw |= again || !typed.is_empty();
//!         for key in typed {
//!             field.press(&mut keys, key, &mut text, MOST);
//!         }
//!         draw |= field.step(&text, &keys);
//!         if std::mem::take(&mut draw) {
//!             field.around(&mut c, &f, &text, |c| {
//!                 c.fill(c.bounds(), 0xFFFF_FFFF);
//!                 c.round_rect(Rect::new(40, 200, 680, 312), 36.0, 0xFFF0_F0F0);
//!                 // its words, and what could be there, begin at one place (points, two pixels each) and have so much room
//!                 if text.is_empty() {
//!                     hint(c, &f, BODY, "Search", 36.0, 116.0, 288.0, 0xFF70_7070);
//!                 }
//!                 words(c, &f, BODY, &text, 36.0, 116.0, 288.0, 0xFF00_0000);
//!             });
//!             keys.draw_grey(&mut c, &fonts);
//!             screen.show_all(&c);
//!         }
//!         let next = keys.next_tick().map(|at| at.saturating_duration_since(Instant::now()));
//!         let mut next = events.recv_timeout(next.into_iter().chain([field.wait()]).min().unwrap_or(Duration::from_secs(1))).ok();
//!         // (the caret is another one as it goes and comes)
//!         draw |= next.is_none() && !field.lives(&text).is_empty();
//!         // all that has happened is heard before anything is drawn: a finger goes further than one step a picture, and a key is held only as long as it is
//!         while let Some(e) = next.take().or_else(|| events.try_recv().ok()) {
//!             draw = true;
//!             if !matches!(e.kind, TOUCH_DOWN | TOUCH_MOVE | TOUCH_UP) {
//!                 continue;
//!             }
//!             // a touch that begins on the keyboard is the keyboard's until it lifts
//!             if on_keys || e.kind == TOUCH_DOWN && e.y >= keyboard::TOP {
//!                 on_keys = e.kind != TOUCH_UP;
//!                 let before = field.before(&text).to_string();
//!                 for key in keys.touch(e.kind, e.x, e.y, &before) {
//!                     field.press(&mut keys, key, &mut text, MOST);
//!                 }
//!             } else if field.touch(&mut text, e.kind, e.x as f32 / 2.0, e.y as f32 / 2.0).is_none() {
//!                 // what else is on the page
//!             }
//!         }
//!         if field.took() {
//!             // a finger that stayed on the words has them now: let go of what it pressed on the page
//!         }
//!     }
//! }
//! ```
use super::{letters, Did, Ground, Kind, Line, Take, Text};
use crate::{
    device::{TOUCH_DOWN, TOUCH_UP},
    faceplate::{Style, Typography, SCALE},
    keyboard::{Key, Keyboard},
    Canvas, Color, Rect,
};
use std::{cell::{Cell, RefCell}, ops::Range, time::{Duration, Instant}};

/// Its name: there is one of them on a page.
const ID: u64 = 1;
/// At an end of what can be seen of a long text one letter more comes in sight for each such time.
const LETTER: Duration = Duration::from_millis(45);
/// Her ring is drawn again so often.
const BREATH: Duration = Duration::from_millis(33);
/// Nothing of it asks for a turn: the longest it waits.
const RESTS: Duration = Duration::from_secs(1);

/// Where the words of the field stand.
#[derive(Clone, Copy, Debug)]
struct Here {
    x: f32,
    top: f32,
    w: f32,
    style: Style,
    /// How far the canvas had moved by then what was drawn on it (`Canvas::shifted`): what is laid over it goes with it, to the pixel.
    shift: i32,
}
/// A page is drawn around a field: what `here` answers from, and what it learns.
#[derive(Default)]
struct Drawn {
    /// Where one writes, and the first letter that was seen: places in the words as they are drawn (of a password in its dots).
    caret: usize,
    from: usize,
    to: usize,
    here: Option<Here>,
    /// How long each line is, if it has several.
    lines: Vec<usize>,
    /// A hint stands where the words will begin.
    hint: bool,
}
thread_local!(static DRAWN: RefCell<Option<Drawn>> = const { RefCell::new(None) });

/// The words of a field, drawn: `text` (dots, for a password) from x on, on the line that begins at `top`, as much of it as `w` has room for. Of the field one writes in
/// that is the part one writes at; of any other one its beginning.
#[allow(clippy::too_many_arguments)]
pub fn words(cv: &mut Canvas, f: &Typography, style: impl Into<Style>, text: &str, x: f32, top: f32, w: f32, ink: Color) {
    let style = style.into();
    match stands(f, style, text, x, top, w, cv.shift_y()) {
        Some(part) => f.label(cv, style, &text[part], x, top, ink),
        None => f.label(cv, style, &f.fit(style, text, w), x, top, ink),
    }
}
/// The same for an application that draws them itself: the words of the field one writes in stand here. Which part of them is to be drawn there. None: no `Field` has
/// them in hand. (On a canvas that is moved, `Canvas::shifted`, it is `words` that knows of it.)
pub fn here(f: &Typography, style: impl Into<Style>, text: &str, x: f32, top: f32, w: f32) -> Option<Range<usize>> {
    stands(f, style.into(), text, x, top, w, 0)
}
fn stands(f: &Typography, style: Style, text: &str, x: f32, top: f32, w: f32, shift: i32) -> Option<Range<usize>> {
    DRAWN.with(|d| {
        let mut d = d.borrow_mut();
        let d = d.as_mut()?;
        d.here = Some(Here { x, top, w, style, shift });
        let mut steps = vec![(0, 0.0f32)];
        let mut end = letters::next(text, 0);
        f.steps(style, text, |at, wide| {
            if at >= end {
                steps.push((at, wide));
                end = letters::next(text, at);
            }
        });
        let of = |at: usize| steps.iter().rposition(|s| s.0 <= at).unwrap_or(0);
        let (caret, all) = (of(d.caret.min(text.len())), steps[steps.len() - 1].1);
        // the caret is always in sight, and never more is hidden than has to be (the caret itself takes two)
        let room = w - 2.0;
        let mut from = of(d.from.min(text.len())).min(caret);
        while from < caret && steps[caret].1 - steps[from].1 > room {
            from += 1;
        }
        while from > 0 && all - steps[from - 1].1 <= room {
            from -= 1;
        }
        let to = steps.iter().rposition(|s| s.1 - steps[from].1 <= w + 0.5).unwrap_or(from).max(from);
        (d.from, d.to) = (steps[from].0, if to + 1 == steps.len() { text.len() } else { steps[to].0 });
        Some(d.from..d.to)
    })
}

/// What could stand in a field that is empty, drawn where its words will stand: to the pixel, whether one writes there or not. (The caret keeps clear of it. It stood 3 to 5
/// points beside that place in half of the applications, and went there as soon as something was typed. 27 December 2026, the owner: "lots of things still have pixel
/// shfit".)
#[allow(clippy::too_many_arguments)]
pub fn hint(cv: &mut Canvas, f: &Typography, style: impl Into<Style>, words: &str, x: f32, top: f32, w: f32, ink: Color) {
    let style = style.into();
    hinted();
    f.label(cv, style, &f.fit(style, words, w), x, top, ink);
}
/// One stands there already: what is drawn now is only what belongs to the field, over a picture of the page.
pub fn hinted() {
    DRAWN.with_borrow_mut(|d| d.iter_mut().for_each(|d| d.hint = true));
}

/// `text` in lines no wider than `w`, with all of its letters: a space that was only just typed is there, and a word longer than any line is
/// broken. A field of several lines is as high as these, and draws them.
pub fn wrap(f: &Typography, style: impl Into<Style>, text: &str, w: f32) -> Vec<String> {
    super::set(f, style, text, 0.0, 0.0, w).iter().map(|l| text[l.from..l.to].to_string()).collect()
}
/// The words of a field of several lines, as `wrap` made them: the first one begins at `top`, each stands under the one before.
#[allow(clippy::too_many_arguments)]
pub fn lines(cv: &mut Canvas, f: &Typography, style: impl Into<Style>, lines: &[String], x: f32, top: f32, w: f32, ink: Color) {
    let style = style.into();
    stand(style, lines.iter().map(String::len).collect(), x, top, w, cv.shift_y());
    for (n, line) in lines.iter().enumerate() {
        f.label(cv, style, line, x, top + style.line * n as f32, ink);
    }
}
/// The same for a text that may be long, and is broken already: each line is a part of it, from here to there (what ends a paragraph is in none). Only those are drawn
/// that can be seen.
#[allow(clippy::too_many_arguments)]
pub fn parts(cv: &mut Canvas, f: &Typography, style: impl Into<Style>, text: &str, parts: &[(usize, usize)], x: f32, top: f32, w: f32, ink: Color) {
    let style = style.into();
    stand(style, parts.iter().map(|p| p.1 - p.0).collect(), x, top, w, cv.shift_y());
    let (from, to) = (cv.clip().y0 as f32 / SCALE - top, cv.clip().y1 as f32 / SCALE - top);
    let first = ((from / style.line).floor() - 1.0).max(0.0) as usize;
    let many = ((to - from) / style.line).max(0.0) as usize + 4;
    for (n, &(a, b)) in parts.iter().enumerate().skip(first).take(many) {
        f.label(cv, style, text.get(a..b).unwrap_or(""), x, top + style.line * n as f32, ink);
    }
}
/// The same as `lines` for an application that draws them itself, as `here`. True: a `Field` has it in hand, and its caret.
pub fn here_in_lines(style: impl Into<Style>, lines: &[String], x: f32, top: f32, w: f32) -> bool {
    stand(style.into(), lines.iter().map(String::len).collect(), x, top, w, 0)
}
fn stand(style: Style, lines: Vec<usize>, x: f32, top: f32, w: f32, shift: i32) -> bool {
    DRAWN.with_borrow_mut(|d| d.as_mut().map(|d| {
        d.here = Some(Here { x, top, w, style, shift });
        d.lines = lines;
    }).is_some())
}

struct Inner {
    take: Take,
    here: Option<Here>,
    /// Its lines, if it has several; and between which heights they can be seen.
    lines: Vec<Line>,
    between: Option<(f32, f32)>,
    /// Which part of it is seen (places in the words as they are drawn).
    from: usize,
    to: usize,
    kind: Kind,
    most: usize,
    awake: bool,
    /// A hint stands in it.
    hint: bool,
    /// The page is dark by its own colours, not by its canvas.
    dark: bool,
    /// All of the text is to be taken once it stands there.
    all: bool,
    /// It has scrolled off the glass: what is taken of it stays, and nobody sees or touches it.
    away: bool,
    fonts: Option<Typography>,
    /// The latest moment a picture was made for, and when the text ran on last.
    last: Option<Instant>,
    ran: Option<Instant>,
    /// Where all of it was drawn last, and when the caret is drawn again.
    was: Option<Rect>,
    breath: Option<Instant>,
}
/// See the module.
pub struct Field(RefCell<Inner>, Cell<bool>);

impl Default for Field {
    fn default() -> Field {
        Field::new(400)
    }
}
impl Field {
    /// One that takes `most` bytes.
    pub fn new(most: usize) -> Field {
        Field(RefCell::new(Inner { take: Take::default(), here: None, lines: Vec::new(), between: None, from: 0, to: 0, kind: Kind::Write, most, awake: true, hint: false, dark: false, all: false, away: false, fonts: None, last: None, ran: None, was: None, breath: None }), Cell::new(false))
    }
    /// A password: put in, never taken out. `dots`: it is drawn as dots now, not as it is.
    pub fn password(self, dots: bool) -> Field {
        self.dots(dots);
        self
    }
    pub fn dots(&self, dots: bool) {
        self.kind(if dots { Kind::Secret } else { Kind::Shown });
    }
    pub fn kind(&self, kind: Kind) {
        let mut i = self.0.borrow_mut();
        if i.kind != kind {
            // (its places are others from now on)
            (i.kind, i.from, i.to) = (kind, 0, 0);
        }
    }
    /// Its page is drawn in dark colours (one on a canvas in the dark needs not say so).
    pub fn dark(&self, yes: bool) {
        self.0.borrow_mut().dark = yes;
    }
    /// Without Violet's ring among its words: an application that was built for the phone cannot hand her anything.
    pub fn without_ring(self) -> Field {
        self.0.borrow_mut().take.violet = false;
        self
    }
    /// Its page has this colour, not white or black.
    pub fn on(&self, page: crate::Color) {
        self.0.borrow_mut().take.page = Some(page);
    }
    /// The keyboard is up for it, or not.
    pub fn awake(&self, yes: bool) {
        let mut i = self.0.borrow_mut();
        if i.awake != yes {
            i.awake = yes;
            i.take.anew();
        }
    }
    /// The words stand between these heights.
    pub fn room(&self, top: f32, foot: f32) {
        self.0.borrow_mut().take.room = (top, foot);
    }
    /// Lines that scroll can be seen between these heights: over them lies the head of the page, under them the keyboard.
    pub fn between(&self, top: f32, foot: f32) {
        self.0.borrow_mut().between = Some((top, foot));
        self.room(top, foot);
    }
    /// Another page, or another text in it.
    pub fn clear(&self) {
        let mut i = self.0.borrow_mut();
        i.take.clear();
        (i.here, i.from, i.to) = (None, 0, 0);
        i.lines.clear();
    }
    /// All of it is taken once it stands there: a name that is to be another one.
    pub fn all(&self) {
        self.0.borrow_mut().all = true;
    }
    /// The page begins to move with the field on it: what is taken is let go of at once, the caret stays where it is. True: there was something,
    /// and the page has to be drawn without it.
    pub fn goes(&self, text: &str) -> bool {
        let mut i = self.0.borrow_mut();
        let (open, at) = (i.take.open(), i.take.caret_in(ID, text));
        if open {
            i.take.clear();
            i.with(text, |take, _, texts| texts.iter().for_each(|t| take.take(t, at..at)));
        }
        open
    }
    /// The caret stands at its end from now on, and nothing is taken.
    pub fn at_end(&self) {
        let mut i = self.0.borrow_mut();
        i.take.clear();
        i.from = 0;
    }

    /// Draw the page the field is on, and what belongs to it over that.
    pub fn around<R>(&self, cv: &mut Canvas, f: &Typography, text: &str, page: impl FnOnce(&mut Canvas) -> R) -> R {
        self.begins(text);
        let part = cv.clip() != cv.bounds();
        let out = page(cv);
        let drawn = DRAWN.take();
        let mut i = self.0.borrow_mut();
        if let Some(d) = drawn {
            // (another part of the page is drawn, and the field is not in it; or it has scrolled off the glass)
            let elsewhere = d.here.is_none() && i.here.is_some();
            if elsewhere && (!part || i.away) {
                i.away = true;
                return out;
            }
            // (what stands over its words, the row with Violet's ring that never rests, is drawn there all the same: it stands where it stood)
            if !elsewhere {
                let stood = (i.here.map(|h| (h.x, h.top)), i.from, i.to, i.hint, std::mem::take(&mut i.lines));
                i.here = d.here;
                (i.away, i.hint) = (false, d.hint);
                if let Some(h) = d.here {
                    (i.from, i.to) = (d.from, d.to);
                    let mut at = 0;
                    i.lines = d.lines.iter().enumerate().map(|(n, long)| {
                        // (what ends a paragraph is in no line)
                        at += usize::from(n > 0 && text.as_bytes().get(at) == Some(&b'\n'));
                        at += long;
                        Line { from: at - long, to: at, x: h.x, y: h.top + h.style.line * n as f32 }
                    }).collect();
                }
                // (a key came since the last picture, and a turn of the loop asked where its letter ends before it was set: only now anybody knows)
                if stood != (i.here.map(|h| (h.x, h.top)), i.from, i.to, i.hint, i.lines.clone()) {
                    i.take.set_anew();
                }
            }
        }
        let ground = if i.dark || cv.is_dark() { Ground::Dark } else { Ground::Light };
        let now = i.last.unwrap_or_else(crate::frame::time);
        if i.here.is_some() && std::mem::take(&mut i.all) {
            i.with(text, |take, f, texts| {
                texts.iter().for_each(|t| take.take(t, 0..text.len()));
                take.at_once(f, texts, now);
            });
        }
        // (the first picture of a field has all of it already, before a key or a finger was in it)
        if i.here.is_some() && i.awake && i.take.at(ID).is_none() {
            i.with(text, |take, f, texts| {
                texts.iter().for_each(|t| take.take(t, text.len()..text.len()));
                take.at_once(f, texts, now);
            });
        }
        let was = cv.shift_y();
        cv.set_shift_y(i.here.map_or(was, |h| h.shift));
        i.with(text, |take, f_, texts| {
            take.step(f_, texts, now);
            take.draw(cv, f, texts, ground);
        });
        cv.set_shift_y(was);
        i.was = i.covers(text);
        out
    }

    /// Draw the page for a picture of it that is moved: its words stand where they stand, without a caret and with nothing over them.
    pub fn bare<R>(&self, text: &str, page: impl FnOnce() -> R) -> R {
        self.begins(text);
        let out = page();
        DRAWN.take();
        out
    }
    /// What is drawn from here on finds its words in hand.
    fn begins(&self, text: &str) {
        let i = self.0.borrow();
        let caret = i.take.at(ID).filter(|_| i.take.caret_in(ID, text) != text.len() || i.take.any()).unwrap_or(text.len());
        DRAWN.set(Some(Drawn { caret: seen(i.kind, text, letters::place(text, caret)), from: i.from, to: i.to, ..Drawn::default() }));
    }

    /// A touch (points). None: it is the application's own. Some: the text has it, and whatever the application held for this finger it lets
    /// go of. `Did::Caret`: one writes here now, the keyboard comes up. What was put in is in `text` already.
    pub fn touch(&self, text: &mut String, kind: u16, x: f32, y: f32) -> Option<Did> {
        let mut i = self.0.borrow_mut();
        if i.away {
            return None;
        }
        let now = i.now(Instant::now());
        match kind {
            TOUCH_DOWN => i.with(text, |take, f, texts| take.down(f, texts, x, y, now)).then_some(Did::Yes),
            TOUCH_UP => match i.with(text, |take, f, texts| take.up(f, texts, now)) {
                Did::Not | Did::Gone => None,
                did => {
                    did.put(text);
                    #[cfg(not(test))]
                    did.told();
                    Some(did)
                }
            },
            _ => i.with(text, |take, f, texts| take.moved(f, texts, x, y, now)).then_some(Did::Yes),
        }
    }
    /// The finger that is down became its own while it stayed (`step`): once true, then the application lets go of what it held.
    pub fn took(&self) -> bool {
        self.1.take()
    }
    /// The finger was taken away without being lifted.
    pub fn cancel(&self) {
        self.0.borrow_mut().take.cancel();
    }

    /// A key, at the caret, as `Keyboard::press` takes one. False: it changed nothing.
    pub fn press(&self, keys: &mut Keyboard, key: Key, text: &mut String, most: usize) -> bool {
        let mut i = self.0.borrow_mut();
        i.most = most;
        // (all of it is to be taken, and nobody has seen it yet)
        if i.all && !matches!(key, Key::Shift | Key::Page(_) | Key::Go) {
            i.all = false;
            text.clear();
            return key == Key::Back || i.take.press(ID, keys, key, text, most);
        }
        i.take.press(ID, keys, key, text, most)
    }
    /// Where one writes in it, or where the end is that a finger moves: an application that shows only some of its lines has this one in sight.
    pub fn at(&self, text: &str) -> usize {
        let i = self.0.borrow();
        i.take.at(ID).filter(|_| i.take.any()).map_or_else(|| i.take.caret_in(ID, text), |at| letters::place(text, at))
    }
    /// How fast its lines have to run under the finger that takes something of them at an edge of what can be seen (points a second; more than nothing: what is further
    /// down comes up). The application moves them, and says so with `again`.
    pub fn runs(&self) -> f32 {
        self.0.borrow().take.runs()
    }
    /// Its lines have moved under the finger that is down.
    pub fn again(&self, text: &str) {
        let mut i = self.0.borrow_mut();
        let now = i.now(Instant::now());
        i.with(text, |take, f, texts| take.again(f, texts, now));
    }
    /// What stands before the caret: what the keyboard weighs a touch by.
    pub fn before<'t>(&self, text: &'t str) -> &'t str {
        self.0.borrow().take.before(ID, text)
    }

    /// Once a turn of the loop. True: it is to be drawn again.
    pub fn step(&self, text: &str, keys: &Keyboard) -> bool {
        self.step_at(text, keys, crate::frame::time())
    }
    /// The same at `now` (for a test: it never waits).
    pub fn step_at(&self, text: &str, keys: &Keyboard, now: Instant) -> bool {
        let mut i = self.0.borrow_mut();
        let now = i.now(now);
        i.last = Some(now);
        if i.awake {
            // (nothing is said about what is taken: whatever is typed goes in its place)
            let at = i.take.caret_in(ID, text);
            if i.kind == Kind::Write && i.take.taken().is_none_or(|t| t.1.is_empty()) { keys.sees(&text[..at], text[at..].chars().next()) } else { keys.sees("", Some('x')) }
        }
        let by = keys.lead();
        let led = i.with(text, |take, f, texts| take.lead(f, texts, ID, by, now)).is_some();
        // under a finger at an end of a long text the next letters come in sight
        let words = i.words(text);
        if let Some(h) = i.here.filter(|_| i.lines.is_empty() && i.take.has_finger() && i.ran.is_none_or(|at| now.saturating_duration_since(at) >= LETTER)) {
            let x = i.take.finger().0;
            let to = if x > h.x + h.w - 8.0 && i.to < words.len() {
                Some(letters::next(&words, i.from))
            } else if x < h.x + 4.0 && i.from > 0 {
                Some(letters::prev(&words, i.from))
            } else {
                None
            };
            if let Some(to) = to {
                (i.from, i.ran) = (to, Some(now));
                i.to = letters::next(&words, i.to.min(words.len()));
                i.with(text, |take, f, texts| take.again(f, texts, now));
            }
        }
        let step = i.with(text, |take, f, texts| take.step(f, texts, now));
        self.1.set(self.1.get() || step.took);
        led || step.moves || step.took || i.ran == Some(now)
    }
    /// One turn for a page that draws only what changes: which part of the glass that is. Where it moves, and where it was; or, when all is at
    /// rest, the caret as it goes and comes.
    pub fn turn(&self, text: &str, keys: &Keyboard) -> Option<Rect> {
        if self.step(text, keys) {
            // (where it was drawn last, whoever asked for that: the first time the caret goes somewhere it stayed where it had been as well)
            let mut i = self.0.borrow_mut();
            return i.was.into_iter().chain(i.covers(text)).reduce(|a, b| a.union(b));
        }
        let now = Instant::now();
        let mut i = self.0.borrow_mut();
        let ring = i.breath.is_none_or(|at| now >= at);
        if ring {
            i.breath = Some(now + BREATH);
        }
        i.with(text, |take, _, texts| take.blinked(texts).into_iter().chain(take.ring_at().filter(|_| ring)).reduce(|a, b| a.union(b)))
    }
    /// How long until the next `turn`: until something of it moves, or the caret is another one, as it goes and comes.
    pub fn wait(&self) -> Duration {
        let i = self.0.borrow();
        let now = Instant::now();
        let ring = i.take.ring_at().map(|_| i.breath.map_or(Duration::ZERO, |at| at.saturating_duration_since(now)));
        let caret = i.take.blinks(i.now(now));
        drop(i);
        [self.due(), ring, caret].into_iter().flatten().fold(RESTS, Duration::min)
    }
    /// How long until it wants a turn by itself: the next frame, while something of it moves.
    pub fn due(&self) -> Option<Duration> {
        let i = self.0.borrow();
        if i.take.moving() {
            return Some(crate::frame::due());
        }
        i.take.due(i.now(Instant::now())).or_else(|| i.take.has_finger().then_some(LETTER))
    }
    pub fn moving(&self) -> bool {
        self.0.borrow().take.moving()
    }
    /// Where on the glass all of it is now. An application that draws only what changes draws this again while it moves, and where it was in
    /// the frame before.
    pub fn covers(&self, text: &str) -> Option<Rect> {
        self.0.borrow_mut().covers(text)
    }
    /// Something of it is at this place of the page (points): a finger there is not one that pushes the page.
    pub fn over(&self, text: &str, x: f32, y: f32) -> bool {
        let (x, y) = ((x * crate::faceplate::SCALE) as i32, (y * crate::faceplate::SCALE) as i32);
        self.covers(text).is_some_and(|r| r.contains(x, y))
    }
    /// What goes on moving when all else is at rest: the caret, her ring.
    pub fn lives(&self, text: &str) -> Vec<Rect> {
        self.0.borrow_mut().with(text, |take, _, texts| take.lives(texts))
    }
    /// Something of it is taken.
    pub fn any(&self) -> bool {
        self.0.borrow().take.any()
    }
    /// Where a word of its menu stands (for a test).
    pub fn word_at(&self, word: super::Word) -> Option<(f32, f32)> {
        self.0.borrow().take.word_at(word)
    }
    pub fn taken<'t>(&self, text: &'t str) -> &'t str {
        self.0.borrow().take.taken().and_then(|t| text.get(t.1)).unwrap_or("")
    }
}

/// A place in the text as a place in its words as they are drawn, and back.
fn seen(kind: Kind, text: &str, at: usize) -> usize {
    if kind != Kind::Secret {
        return at;
    }
    let (mut n, mut i) = (0, 0);
    while i < at {
        i = letters::next(text, i);
        n += 1;
    }
    n * "•".len()
}
fn real(kind: Kind, text: &str, at: usize) -> usize {
    if kind != Kind::Secret {
        return letters::place(text, at);
    }
    (0..at / "•".len()).fold(0, |i, _| letters::next(text, i))
}

impl Inner {
    fn covers(&mut self, text: &str) -> Option<Rect> {
        let all = self.with(text, |take, _, texts| take.boxes(texts));
        // (the words of a long one run along with the caret)
        let words = self.here.filter(|_| self.lines.is_empty()).map(|h| crate::faceplate::bounds(h.x - 3.0, h.top - 2.0, h.w + 6.0, h.style.line + 4.0));
        all.into_iter().chain(words).reduce(|a, b| a.union(b))
    }
    /// Never before the picture a touch answers to, which may be made for a moment to come.
    fn now(&self, now: Instant) -> Instant {
        self.last.map_or(now, |last| last.max(now))
    }
    fn words<'t>(&self, text: &'t str) -> std::borrow::Cow<'t, str> {
        if self.kind == Kind::Secret { "•".repeat(seen(self.kind, text, text.len()) / 3).into() } else { text.into() }
    }
    fn with<R>(&mut self, text: &str, act: impl FnOnce(&mut Take, &Typography, &[Text]) -> R) -> R {
        let fonts = self.fonts.get_or_insert_with(Typography::load);
        let Some(h) = self.here else { return act(&mut self.take, fonts, &[]) };
        if let Some(last) = self.lines.last() {
            let (top, foot) = self.between.unwrap_or((0.0, 800.0));
            let seen = [h.x - 4.0, (h.top - 14.0).max(top), h.x + h.w + 4.0, (last.y + h.style.line + 14.0).min(foot)];
            let t = Text { kind: self.kind, ..Text::write(ID, text, &self.lines, h.style, seen, self.most).awake_if(self.awake).hinted(self.hint) };
            return act(&mut self.take, fonts, &[t]);
        }
        let (from, to) = (real(self.kind, text, self.from), real(self.kind, text, self.to.max(self.from)));
        let line = [Line { from, to: if self.to == 0 { text.len() } else { to }, x: h.x, y: h.top }];
        // (its box is higher than its words, and all of it is the field)
        let t = Text { kind: self.kind, ..Text::write(ID, text, &line, h.style, [h.x - 4.0, h.top - 14.0, h.x + h.w + 4.0, h.top + h.style.line + 14.0], self.most).one_line().awake_if(self.awake).hinted(self.hint) };
        act(&mut self.take, fonts, &[t])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{device::TOUCH_MOVE, faceplate::{self as fp, SCALE}, select::{tests::{one_look, OneLook}, Word}};

    const BODY: Style = Style { mono: false, size: 14.0, line: 20.0, weight: 400, tracking_em: -0.006, uppercase: false };

    /// A page with a field, drawn as the stores' are, and a hand.
    struct Phone {
        field: Field,
        text: String,
        keys: Keyboard,
        f: Typography,
        cv: Canvas,
        dots: bool,
        shown: String,
        _look: OneLook,
    }
    impl Phone {
        fn new(text: &str) -> Phone {
            let mut p = Phone { field: Field::new(120), text: text.into(), keys: Keyboard::default().leading(), f: Typography::load(), cv: Canvas::new(crate::W, crate::H), dots: false, shown: String::new(), _look: one_look() };
            p.frame();
            p
        }
        fn frame(&mut self) {
            let words = if self.dots { "•".repeat(self.text.chars().count()) } else { self.text.clone() };
            let (f, shown) = (&self.f, &mut self.shown);
            self.field.around(&mut self.cv, f, &self.text, |cv| {
                cv.fill(cv.bounds(), 0xFFFF_FFFF);
                let part = here(f, BODY, &words, 62.0, 90.0, 230.0).expect("a field has it in hand");
                f.label(cv, BODY, &words[part.clone()], 62.0, 90.0, 0xFF00_0000);
                *shown = words[part].into();
            });
        }
        fn turns(&mut self, ms: u64) -> bool {
            let mut took = false;
            for _ in 0..ms.div_ceil(16) {
                let last = self.field.0.borrow().last.unwrap_or_else(crate::frame::time);
                self.field.0.borrow_mut().last = Some(last + Duration::from_millis(16));
                self.field.step(&self.text, &self.keys);
                took |= self.field.took();
                self.frame();
            }
            took
        }
        fn touch(&mut self, kind: u16, x: f32, y: f32) -> Option<Did> {
            let did = self.field.touch(&mut self.text, kind, x, y);
            self.frame();
            did
        }
        fn tap(&mut self, x: f32) -> Option<Did> {
            self.touch(TOUCH_DOWN, x, 100.0);
            self.turns(48);
            let did = self.touch(TOUCH_UP, x, 100.0);
            self.turns(64);
            did
        }
        fn x(&self, part: &str) -> f32 {
            62.0 + self.f.width(BODY, &self.shown[..self.shown.find(part).unwrap()])
        }
        fn word(&mut self, word: Word) -> Option<Did> {
            let (x, y) = self.field.word_at(word).unwrap_or_else(|| panic!("no {word:?}"));
            self.touch(TOUCH_DOWN, x, y);
            self.turns(48);
            let did = self.touch(TOUCH_UP, x, y);
            self.turns(300);
            did
        }
    }

    impl Phone {
        /// The middle of the caret on the glass, in pixels: the picture against the same one without it. None: there is none.
        fn caret(&mut self) -> Option<f32> {
            let mut bare = Canvas::new(crate::W, crate::H);
            bare.fill(bare.bounds(), 0xFFFF_FFFF);
            self.f.label(&mut bare, BODY, &self.shown, 62.0, 90.0, 0xFF00_0000);
            let at: Vec<usize> = (0..bare.px.len()).filter(|i| bare.px[*i] != self.cv.px[*i]).map(|i| i % crate::W).collect();
            Some((at.iter().min()? + at.iter().max()? + 1) as f32 / 2.0)
        }
        fn types(&mut self, key: Key) {
            self.field.press(&mut self.keys, key, &mut self.text, 120);
        }
    }

    /// The owner, 28 December: "cursor jumps around". On the phone it stood in or before the last letter for a picture or more after each one. Whatever an application does between a key and its picture, and
    /// in whatever order, the caret stands behind the letter in the very picture the letter comes in: typed at the end, in the middle, and taken away; a long text, too.
    #[test]
    fn the_caret_stands_behind_the_letter_in_the_letters_own_picture() {
        for stepped in 0..3 {
            let mut p = Phone::new("");
            let holds = |p: &mut Phone, what: &str| {
                for _ in 0..stepped {
                    p.field.step(&p.text, &p.keys);
                }
                p.frame();
                for picture in 0..3 {
                    let at = p.field.0.borrow().take.at(ID).unwrap();
                    let from = p.field.0.borrow().from;
                    let (before, after) = (p.text[..at].chars().last(), p.text[at..].chars().next());
                    let want = fp::px(62.0 + p.f.width(BODY, &p.text[from..at]) + if p.text.is_empty() { 0.0 } else { crate::select::clear(before, after) });
                    let is = p.caret().unwrap_or(-1.0);
                    assert!((is - want as f32).abs() <= 2.5, "{what}, stepped {stepped}, picture {picture}: {:?} is at {is} and not at {want}", p.text);
                    p.field.step(&p.text, &p.keys);
                    p.frame();
                }
            };
            for c in "the quick brown fox jumps over the lazy dog and goes on".chars() {
                p.types(if c == ' ' { Key::Space } else { Key::Char(c) });
                holds(&mut p, "typed");
            }
            for _ in 0..40 {
                p.types(Key::Back);
                holds(&mut p, "taken away");
            }
            p.tap(62.0);
            for c in "abc".chars() {
                p.types(Key::Char(c));
                holds(&mut p, "in the middle");
            }
        }
    }

    /// The application changes what was written, or gives it back late: whoever writes in the middle goes on there, and at the end behind it.
    #[test]
    fn a_text_that_comes_back_changed_leaves_the_caret_between_its_letters() {
        for (was, before, is, stands) in [
            ("tide  table", "tide ", "tide table", "tide "),
            ("tide table", "tide", "The tide table", "The tide"),
            ("tide table", "tide", "tide table and more", "tide"),
            ("tide table", "tide table", "Tide table.", "Tide table."),
            ("tide table", "tide ta", "tide chart", "tide chart"),
            ("tide table", "ti", "", ""),
            ("tide table", "ti", "moon", "moon"),
        ] {
            let mut p = Phone::new(was);
            p.field.0.borrow_mut().with(was, |take, _, texts| take.take(&texts[0], before.len()..before.len()));
            p.frame();
            assert_eq!(p.field.before(was), before);
            p.text = is.into();
            assert_eq!(p.field.before(is), stands, "asked before it is drawn");
            p.frame();
            assert_eq!(p.field.before(is), stands, "{was:?} to {is:?}");
            p.types(Key::Char('x'));
            assert_eq!(p.text, format!("{stands}x{}", &is[stands.len()..]));
        }
    }

    #[test]
    fn an_empty_field_has_its_caret_before_anything_is_typed_and_only_while_one_can_type() {
        let caret = |p: &Phone| (0..p.cv.px.len()).filter(|i| p.cv.px[*i] != 0xFFFF_FFFF).count();
        let mut p = Phone::new("");
        assert!((40..200).contains(&caret(&p)), "{}", caret(&p));
        p.turns(100);
        assert!((40..200).contains(&caret(&p)));
        // without a keyboard there is none; and with one again it is back
        p.field.awake(false);
        p.turns(400);
        assert_eq!(caret(&p), 0);
        p.field.awake(true);
        p.turns(200);
        assert!(caret(&p) > 40);
        // a field that is left and opened again begins anew
        p.field.clear();
        p.frame();
        assert!(caret(&p) > 40);
    }

    /// What could be written there stands where it will stand once it is written, to the pixel, and the caret before it.
    #[test]
    fn the_hint_stands_where_the_words_will_and_the_caret_touches_neither() {
        let f = Typography::load();
        let picture = |text: &str, awake: bool| {
            let (field, mut cv) = (Field::new(40), Canvas::new(crate::W, 400));
            field.awake(awake);
            field.around(&mut cv, &f, text, |cv| {
                cv.fill(cv.bounds(), 0xFFFF_FFFF);
                if text.is_empty() {
                    hint(cv, &f, BODY, "tide table", 62.0, 90.0, 230.0, 0xFF00_0000);
                }
                let part = here(&f, BODY, text, 62.0, 90.0, 230.0).unwrap();
                f.label(cv, BODY, &text[part], 62.0, 90.0, 0xFF00_0000);
            });
            cv
        };
        let inked = |cv: &Canvas| (0..cv.px.len()).filter(|i| cv.px[*i] != 0xFFFF_FFFF).collect::<Vec<_>>();
        let words = picture("tide table", false);
        assert!(words.px[..] == picture("", false).px[..], "the same words in the same place");
        let caret: Vec<usize> = inked(&picture("", true)).into_iter().filter(|i| words.px[*i] == 0xFFFF_FFFF).collect();
        let (left, right) = (caret.iter().map(|i| i % crate::W).min().unwrap(), caret.iter().map(|i| i % crate::W).max().unwrap());
        assert_eq!((left, right), (116, 119), "2 wide, 3 before the words");
        let first = inked(&words).into_iter().map(|i| i % crate::W).min().unwrap();
        assert!(first >= right + 3, "the ground is seen between the two: {right} {first}");
        // a field that says nothing has it where its first letter will be
        let bare = Field::new(40);
        let mut cv = Canvas::new(crate::W, 400);
        bare.around(&mut cv, &f, "", |cv| {
            cv.fill(cv.bounds(), 0xFFFF_FFFF);
            here(&f, BODY, "", 62.0, 90.0, 230.0)
        });
        let at = inked(&cv);
        assert_eq!((at.iter().map(|i| i % crate::W).min(), at.iter().map(|i| i % crate::W).max()), (Some(122), Some(125)));
    }

    /// While nothing happens it wakes the application only for the pictures there are: as the caret goes, and as it comes.
    #[test]
    fn a_caret_that_stands_asks_for_no_pictures() {
        let p = Phone::new("tide");
        let since = |ms: u64| {
            let mut i = p.field.0.borrow_mut();
            let at = Instant::now() + Duration::from_secs(60);
            i.last = Some(at);
            i.with("tide", |take, f, texts| take.step(f, texts, at));
            i.take.caret_still(at - Duration::from_millis(ms));
        };
        for (still, waits) in [(100, 350..450), (560, 0..25), (700, 100..200), (900, 0..25)] {
            since(still);
            let ms = p.field.wait().as_millis() as u64;
            assert!(waits.contains(&ms), "after {still} ms it waits for {ms}");
        }
    }

    #[test]
    fn a_search_has_a_caret_words_to_take_and_a_menu() {
        let mut p = Phone::new("tide table");
        assert_eq!((p.shown.as_str(), p.field.before(&p.text)), ("tide table", "tide table"));
        let x = p.x("table") + 14.0;
        assert_eq!((p.tap(x), p.tap(x)), (Some(Did::Yes), Some(Did::Caret(10))), "the caret stands at that end of the word already");
        p.turns(400);
        assert_eq!(p.field.taken(&p.text), "table");
        for c in "pool".chars() {
            p.field.press(&mut p.keys, Key::Char(c), &mut p.text, 120);
        }
        assert_eq!(p.text, "tide pool");
        p.turns(300);
        // in front of the first word one writes there, and one that has nothing says so
        assert_eq!(p.tap(60.0), Some(Did::Caret(0)));
        p.field.press(&mut p.keys, Key::Typed('s'), &mut p.text, 120);
        assert_eq!((p.text.as_str(), p.field.before(&p.text)), ("stide pool", "s"));
        assert_eq!(p.touch(TOUCH_DOWN, 180.0, 400.0), None);
        assert_eq!(p.touch(TOUCH_UP, 180.0, 400.0), None, "elsewhere it is the page's");
    }

    #[test]
    fn of_a_long_text_the_part_is_seen_in_which_one_writes() {
        let long = "the quick brown fox jumps over the lazy dog and runs down to the sea";
        let mut p = Phone::new(long);
        assert!(long.ends_with(&p.shown) && p.shown.len() < 45, "{}", p.shown);
        assert!(p.f.width(BODY, &p.shown) <= 230.0);
        // the caret goes to the left with a finger that stays at that end, and the text with it
        let start = p.x(&p.shown.clone()[10..12]);
        p.touch(TOUCH_DOWN, start, 100.0);
        assert!(p.turns(420), "it took the finger");
        p.touch(TOUCH_MOVE, 50.0, 100.0);
        p.turns(3000);
        assert!(long.starts_with(&p.shown), "{}", p.shown);
        assert_eq!(p.touch(TOUCH_UP, 50.0, 100.0), Some(Did::Caret(0)));
        p.turns(200);
        // and back again: what is taken grows to its very end
        let x = p.x("quick") + 10.0;
        p.tap(x);
        p.turns(500);
        p.tap(x);
        p.tap(x);
        p.turns(300);
        assert_eq!(p.field.taken(&p.text), "quick");
        let end = p.x("quick") + p.f.width(BODY, "quick");
        p.touch(TOUCH_DOWN, end + 2.0, 116.0);
        p.touch(TOUCH_MOVE, 200.0, 116.0);
        p.touch(TOUCH_MOVE, 330.0, 116.0);
        p.turns(3500);
        assert_eq!(p.field.taken(&p.text), &long[4..]);
        assert!(long.ends_with(&p.shown));
        p.touch(TOUCH_UP, 330.0, 116.0);
        // short again, all of it is seen
        p.field.press(&mut p.keys, Key::Back, &mut p.text, 120);
        p.frame();
        assert_eq!((p.text.as_str(), p.shown.as_str()), ("the", "the"));
    }

    /// All of a long name is taken, and only its end can be seen: no handle stands at the side of the field as if it began there, and a finger there has none. As soon as it is in sight it is there.
    #[test]
    fn an_end_that_is_out_of_sight_has_no_handle() {
        let long = "the quick brown fox jumps over the lazy dog and runs down to the sea";
        let mut p = Phone::new(long);
        p.turns(300);
        let x = p.x("sea") + 6.0;
        p.tap(x);
        p.tap(x);
        p.turns(400);
        assert_eq!(p.field.taken(&p.text), "sea");
        assert!(p.word(Word::All).is_some());
        p.turns(600);
        assert_eq!(p.field.taken(&p.text), long);
        // (the head over the beginning would be over the first letter that is seen)
        let ink = |p: &Phone, x: f32| (120..176).any(|y| p.cv.px[y * crate::W + (x * SCALE) as usize] & 0xff < 90);
        assert!(long.ends_with(&p.shown) && !ink(&p, 60.0) && !ink(&p, 61.0), "{}", p.shown);
        p.touch(TOUCH_DOWN, 60.0, 84.0);
        p.touch(TOUCH_MOVE, 90.0, 84.0);
        assert_eq!(p.field.taken(&p.text), long, "nothing is pulled there");
        p.touch(TOUCH_UP, 90.0, 84.0);
        // short, both of its ends are seen
        let mut p = Phone::new("the sea");
        p.turns(300);
        let x = p.x("sea") + 6.0;
        p.tap(x);
        p.tap(x);
        p.turns(400);
        p.word(Word::All);
        p.turns(600);
        assert!(p.field.taken(&p.text) == "the sea" && ink(&p, 60.5));
    }

    #[test]
    fn a_password_shows_dots_or_itself_and_is_never_copied() {
        let mut p = Phone::new("läm");
        p.dots = true;
        p.field.dots(true);
        p.frame();
        assert_eq!(p.shown, "•••");
        p.tap(68.0);
        p.tap(68.0);
        p.turns(400);
        assert_eq!(p.field.taken(&p.text), "läm", "all of it");
        assert!([Word::Copy, Word::Cut, Word::Violet, Word::All].iter().all(|w| p.field.word_at(*w).is_none()));
        p.field.press(&mut p.keys, Key::Typed('x'), &mut p.text, 120);
        assert_eq!(p.text, "x");
        // shown, one takes it word by word, and still nothing goes out
        (p.dots, p.text) = (false, "blue lamp".into());
        p.field.dots(false);
        p.turns(400);
        let x = p.x("lamp") + 8.0;
        p.tap(x);
        p.tap(x);
        p.turns(400);
        assert_eq!(p.field.taken(&p.text), "lamp");
        assert!([Word::Copy, Word::Cut, Word::Violet].iter().all(|w| p.field.word_at(*w).is_none()));
        assert!(p.word(Word::All).is_some() && p.field.taken(&p.text) == "blue lamp");
    }

    #[test]
    fn a_field_of_several_lines_is_one_text() {
        let f = Typography::load();
        let mut keys = Keyboard::default().leading();
        let mut text = String::from("Snow falls behind your tiles, slowly. It rests when the phone does.\n\nAnd in June ");
        let field = Field::new(400);
        let mut cv = Canvas::new(crate::W, crate::H);
        let mut frame = |field: &Field, text: &str, keys: &Keyboard| {
            field.step(text, keys);
            let lines = wrap(&f, BODY, text, 200.0);
            field.around(&mut cv, &f, text, |cv| {
                cv.fill(cv.bounds(), 0xFFFF_FFFF);
                assert!(here_in_lines(BODY, &lines, 30.0, 300.0, 200.0));
                for (n, l) in lines.iter().enumerate() {
                    f.label(cv, BODY, l, 30.0, 300.0 + 20.0 * n as f32, 0xFF00_0000);
                }
            });
            lines
        };
        let lines = frame(&field, &text, &keys);
        assert_eq!((lines.concat().len() + 2, lines[lines.len() - 1].as_str()), (text.len(), "And in June "), "the space one has just typed is there");
        // two taps in the second line, typed over; then two under each other are taken in one go
        let at = |lines: &[String], word: &str| {
            let n = lines.iter().position(|l| l.contains(word)).unwrap();
            (30.0 + f.width(BODY, &lines[n][..lines[n].find(word).unwrap()]) + 6.0, 300.0 + 20.0 * n as f32 + 10.0)
        };
        let mut twice = |text: &mut String, keys: &Keyboard, (x, y): (f32, f32)| {
            for _ in 0..2 {
                field.touch(text, TOUCH_DOWN, x, y);
                field.touch(text, TOUCH_UP, x, y);
                frame(&field, text, keys);
            }
        };
        let place = at(&lines, "slowly");
        twice(&mut text, &keys, place);
        assert_eq!(field.taken(&text), "slowly");
        for c in "softly".chars() {
            field.press(&mut keys, Key::Typed(c), &mut text, 400);
        }
        assert!(text.contains("your tiles, softly. It rests") && field.before(&text).ends_with("softly"), "{text}");
        let lines = frame_of(&field, &f, &text, &keys);
        let (from, to) = (at(&lines, "rests"), at(&lines, "June"));
        twice(&mut text, &keys, from);
        assert_eq!(field.taken(&text), "rests");
        let end = (from.0 - 6.0 + f.width(BODY, "rests") + 2.0, from.1 + 16.0);
        field.touch(&mut text, TOUCH_DOWN, end.0, end.1);
        field.touch(&mut text, TOUCH_MOVE, end.0, end.1 + 30.0);
        field.touch(&mut text, TOUCH_MOVE, to.0 - 6.0 + f.width(BODY, "June"), to.1 + 16.0);
        assert_eq!(field.taken(&text), "rests when the phone does.\n\nAnd in June");
        // what lies under the head of the page is not touched
        field.touch(&mut text, TOUCH_UP, to.0, to.1);
        field.clear();
        frame_of(&field, &f, &text, &keys);
        field.between(330.0, 700.0);
        assert_eq!((field.touch(&mut text, TOUCH_DOWN, 60.0, 306.0), field.touch(&mut text, TOUCH_UP, 60.0, 306.0)), (None, None));
    }
    fn frame_of(field: &Field, f: &Typography, text: &str, keys: &Keyboard) -> Vec<String> {
        field.step(text, keys);
        let lines = wrap(f, BODY, text, 200.0);
        field.around(&mut Canvas::new(crate::W, crate::H), f, text, |_| here_in_lines(BODY, &lines, 30.0, 300.0, 200.0));
        lines
    }

    #[test]
    fn all_of_a_name_is_taken_at_first_and_a_page_that_moves_lets_go() {
        let mut p = Phone::new("Notes");
        p.field.all();
        p.frame();
        assert_eq!(p.field.taken(&p.text), "Notes");
        p.field.press(&mut p.keys, Key::Typed('J'), &mut p.text, 24);
        assert_eq!(p.text, "J");
        p.turns(300);
        // the picture of a page that moves: the same words in the same place, and nothing over them
        p.text = "tide table".into();
        p.turns(300);
        let (x, bare) = (p.x("table") + 14.0, |p: &mut Phone| {
            let mut cv = Canvas::new(crate::W, crate::H);
            let part = p.field.bare(&p.text, || here(&p.f, BODY, &p.text, 62.0, 90.0, 230.0)).unwrap();
            cv.fill(cv.bounds(), 0xFFFF_FFFF);
            p.f.label(&mut cv, BODY, &p.text[part], 62.0, 90.0, 0xFF00_0000);
            cv
        });
        p.tap(x);
        p.tap(x);
        p.turns(400);
        assert!(p.field.goes(&p.text), "something was taken");
        assert_eq!((p.field.taken(&p.text), p.field.before(&p.text), p.field.goes(&p.text)), ("", "tide table", false));
        let still = bare(&mut p);
        p.frame();
        let r = p.field.lives(&p.text);
        assert!(r.len() <= 1 && (0..still.px.len()).filter(|i| still.px[*i] != p.cv.px[*i]).count() <= 4 * 40, "all that differs is the caret");
    }

    #[test]
    fn a_part_of_the_page_without_the_field_changes_nothing_of_it() {
        let mut p = Phone::new("Notes");
        p.field.all();
        p.frame();
        p.turns(200);
        p.cv.set_clip(Rect::new(0, 800, 720, 900));
        p.field.around(&mut p.cv, &p.f, &p.text, |cv| cv.fill(cv.clip(), 0xFFFF_FFFF));
        p.cv.reset_clip();
        assert_eq!(p.field.taken(&p.text), "Notes");
        // it scrolls off the glass: what is taken stays, and is neither seen nor touched
        let mut cv = Canvas::new(crate::W, crate::H);
        p.field.around(&mut cv, &p.f, &p.text, |cv| cv.fill(cv.bounds(), 0xFFFF_FFFF));
        assert!(cv.px.iter().all(|p| *p == 0xFFFF_FFFF) && p.field.taken(&p.text) == "Notes");
        assert_eq!(p.field.touch(&mut p.text, TOUCH_DOWN, 70.0, 100.0), None);
        p.frame();
        p.field.press(&mut p.keys, Key::Typed('J'), &mut p.text, 24);
        assert_eq!(p.text, "J");
    }

    /// The bar of a store draws nothing of itself outside of the part that is drawn. The row over its field lies outside of it, and Violet's ring in there is drawn again and again: on 28 December that
    /// part of the row was the page's ground, a black box in the dark.
    #[test]
    fn the_row_over_a_field_is_drawn_where_the_field_is_not() {
        let mut p = Phone::new("hello there");
        p.frame();
        let x = p.x("hello") + 6.0;
        p.tap(x);
        p.tap(x);
        p.turns(600);
        p.frame();
        let menu = p.field.0.borrow_mut().with(&p.text, |take, _, texts| take.boxes(texts)).pop().expect("a row of words");
        // (not as far as her ring at its end: that turns by the real clock)
        let part = Rect::new(menu.x0 + 60, menu.y0 + 10, menu.x1 - 160, menu.y0 + 60);
        let whole = p.cv.px.to_vec();
        p.cv.set_clip(part);
        p.field.around(&mut p.cv, &p.f, &p.text, |cv| cv.fill(cv.clip(), 0xFFFF_FFFF));
        p.cv.reset_clip();
        assert!(p.field.taken(&p.text) == "hello" && whole[..] == p.cv.px[..], "{part:?}: {} pixels are others", whole.iter().zip(p.cv.px.iter()).filter(|(a, b)| a != b).count());
    }

    /// As an application draws that draws only what changes (`turn`), onto the picture that is there: every picture of every movement is, dot for dot, what the page is drawn whole. The word that is taken, its
    /// menu that comes, an end that is pulled under the lens, the light through what is copied, what is put in and cut, all of it: nothing of it is beyond what is drawn anew.
    #[test]
    fn drawn_in_parts_every_picture_is_the_whole_page() {
        let _look = one_look();
        for (dark, smoke) in [(false, false), (true, false), (false, true), (true, true)] {
            fp::look::wear(fp::look::settings_from(if smoke { &[("textmenu", "smoke")] } else { &[] }));
            let f = Typography::load();
            let (paper, ink) = if dark { (0xFF00_0000, 0xFFFF_FFFF) } else { (0xFFFF_FFFF, 0xFF00_0000) };
            let keys = Keyboard::default().leading();
            let mut text = String::from("Low water is at 11:42, so the sand is dry from ten until one. Ask Mara for the key to the boathouse before you go, and bring the blue lamp back.");
            let field = Field::new(400).without_ring();
            field.dark(dark);
            field.room(40.0, 780.0);
            crate::clip::own("half past seven");
            let now = Cell::new(Instant::now() + Duration::from_secs(60));
            let page = |cv: &mut Canvas, text: &str| {
                let lines = wrap(&f, BODY, text, 240.0);
                cv.fill(cv.clip(), paper);
                here_in_lines(BODY, &lines, 40.0, 300.0, 240.0);
                for (n, l) in lines.iter().enumerate() {
                    f.label(cv, BODY, l, 40.0, 300.0 + 20.0 * n as f32, ink);
                }
            };
            let mut kept = Canvas::new(crate::W, crate::H);
            field.0.borrow_mut().last = Some(now.get());
            field.around(&mut kept, &f, &text, |cv| page(cv, &text));
            let mut pictures = 0;
            let mut goes = |text: &mut String, what: &str, ms: u64, all_new: bool| {
                for n in 0..ms.div_ceil(16) {
                    now.set(now.get() + Duration::from_millis(16));
                    field.0.borrow_mut().last = Some(now.get());
                    let part = field.turn(text, &keys);
                    let whole_page = all_new && n == 0;
                    if let Some(r) = part.map(|r| r.intersect(kept.bounds())).filter(|_| !whole_page) {
                        kept.set_clip(r);
                        field.around(&mut kept, &f, text, |cv| page(cv, text));
                        kept.reset_clip();
                    } else if whole_page {
                        field.around(&mut kept, &f, text, |cv| page(cv, text));
                    }
                    let mut whole = Canvas::new(crate::W, crate::H);
                    // (the caret is asked for by its own clock, and drawn as it was asked for)
                    field.around(&mut whole, &f, text, |cv| page(cv, text));
                    let other: Vec<(usize, usize)> = (0..whole.px.len()).filter(|i| whole.px[*i] != kept.px[*i]).map(|i| (i % crate::W, i / crate::W)).collect();
                    let box_ = other.iter().fold((9999, 9999, 0, 0), |b, p| (b.0.min(p.0), b.1.min(p.1), b.2.max(p.0), b.3.max(p.1)));
                    assert!(other.is_empty(), "{what}, dark {dark}, picture {n}: {} dots are others, in {box_:?}; drawn anew was {part:?}", other.len());
                    pictures += 1;
                }
            };
            let at = |text: &str, word: &str| {
                let lines = wrap(&f, BODY, text, 240.0);
                let n = lines.iter().position(|l| l.contains(word)).unwrap();
                (40.0 + f.width(BODY, &lines[n][..lines[n].find(word).unwrap()]) + 8.0, 300.0 + 20.0 * n as f32 + 10.0)
            };
            let twice = |text: &mut String, goes: &mut dyn FnMut(&mut String, &str, u64, bool), word: &str| {
                let (x, y) = at(text, word);
                for _ in 0..2 {
                    field.touch(text, TOUCH_DOWN, x, y);
                    goes(text, "a finger", 48, false);
                    field.touch(text, TOUCH_UP, x, y);
                    goes(text, "it lifts", 48, false);
                }
                goes(text, "the menu comes", 600, false);
                assert_eq!(field.taken(text), word);
            };
            let choose = |text: &mut String, goes: &mut dyn FnMut(&mut String, &str, u64, bool), word: Word| {
                let (x, y) = field.word_at(word).unwrap_or_else(|| panic!("no {word:?} for {:?}", field.taken(text)));
                field.touch(text, TOUCH_DOWN, x, y);
                goes(text, "a word is pressed", 64, false);
                let was = text.clone();
                field.touch(text, TOUCH_UP, x, y);
                let new = *text != was;
                goes(text, &format!("{word:?}"), 1200, new);
            };
            twice(&mut text, &mut goes, "boathouse");
            // an end is pulled to the next line and to the side of the glass
            let (x, y) = at(&text, "boathouse");
            let end = (x - 8.0 + f.width(BODY, "boathouse") + 2.0, y + 16.0);
            field.touch(&mut text, TOUCH_DOWN, end.0, end.1);
            for n in 1..=24 {
                field.touch(&mut text, TOUCH_MOVE, end.0 - 8.0 * n as f32, end.1 + n as f32);
                goes(&mut text, "an end is pulled", 16, false);
            }
            field.touch(&mut text, TOUCH_UP, end.0 - 192.0, end.1 + 24.0);
            goes(&mut text, "the menu is back", 600, false);
            choose(&mut text, &mut goes, Word::Copy);
            twice(&mut text, &mut goes, "sand");
            choose(&mut text, &mut goes, Word::All);
            choose(&mut text, &mut goes, Word::Copy);
            twice(&mut text, &mut goes, "lamp");
            choose(&mut text, &mut goes, Word::Cut);
            twice(&mut text, &mut goes, "ten");
            choose(&mut text, &mut goes, Word::Paste);
            assert!(pictures > 600, "{pictures}");
        }
        fp::look::wear(fp::look::settings_from(&[]));
    }

    #[test]
    fn a_page_without_it_draws_as_ever() {
        let f = Typography::load();
        assert_eq!(here(&f, BODY, "tide", 10.0, 10.0, 100.0), None);
        let field = Field::default();
        let mut cv = Canvas::new(crate::W, crate::H);
        field.around(&mut cv, &f, "tide", |cv| cv.fill(cv.bounds(), 0xFFFF_FFFF));
        assert!(cv.px.iter().all(|p| *p == 0xFFFF_FFFF), "and nothing is laid over a page that has no field");
        assert_eq!((field.due(), here(&f, BODY, "tide", 10.0, 10.0, 100.0)), (None, None));
        let _ = fp::SCALE;
    }
}
