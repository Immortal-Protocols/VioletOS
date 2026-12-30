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
    fonts: Option<std::rc::Rc<Typography>>,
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

    /// The same for a page that keeps its fonts with all the rest and cannot lend them: the field has its own.
    pub fn around_page<R>(&self, cv: &mut Canvas, text: &str, page: impl FnOnce(&mut Canvas) -> R) -> R {
        let f = self.0.borrow_mut().fonts.get_or_insert_with(|| std::rc::Rc::new(Typography::load())).clone();
        self.around(cv, &f, text, page)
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
        if let Some(h) = i.here.filter(|_| i.lines.is_empty() && (i.take.has_finger() || i.take.leads()) && i.ran.is_none_or(|at| now.saturating_duration_since(at) >= LETTER)) {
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
        i.take.due(i.now(Instant::now())).or_else(|| (i.take.has_finger() || i.take.leads()).then_some(LETTER))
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
        let fonts = &*self.fonts.get_or_insert_with(|| std::rc::Rc::new(Typography::load())).clone();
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
mod tests;
