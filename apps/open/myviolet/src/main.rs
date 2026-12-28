//! My Violet, the phone's own page (companion/mac/taste/os-store, version 13, pieces 381 and 386, version 14, 410 and 411, and version 20,
//! 570 and 573): what Violet does now and on which Mac, what was made and changed with every version of it, how the phone is. Everything
//! leads somewhere: a page comes from the right, and a finger that goes across it, from anywhere, swipes it back there, one to one, as
//! everywhere on the phone (violet's shop/pages.rs). It is no second Settings: what is set there, it leads to.
//!
//! facts.rs says what is known and where it is from, pages.rs what stands where, draw.rs how it looks, looks.rs what an app and each of its
//! versions looks like, hub.rs what a finger does. This is the loop: it draws a frame only while something moves, and of the page only what
//! moves.
mod draw;
/// The phone and its Mac as two drops of one liquid: the agent's picture of pairing.
#[path = "../../agent/src/drops.rs"]
#[allow(dead_code)]
mod drops;
mod facts;
mod hub;
mod kit;
mod looks;
mod pages;

use hub::{Ask, Hub};
use kit::Tones;
use pages::{Hit, Scr};
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};
use violet::{
    device::{self, TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP},
    faceplate::{self as fp, back, scroll, studio as st, Typography, SCALE},
    keyboard,
    shop::pages::{Pages, Swipe},
    Canvas, Fonts, Rect, Screen,
};

/// Said with its FOCUS_GAINED: the window of an app is still on its way back onto this page (runtime/open/moving.rs). It is said again when that is there.
const FLIES: u16 = 1;

fn tones(scr: &Scr) -> &'static Tones {
    kit::tones(kit::dark() || draw::black(scr))
}

fn edges_of(hub: &Hub, n: usize) -> fp::edges::Page {
    let o = &hub.open[n];
    draw::edges(&o.scr, &o.page, o.list.shown(), tones(&o.scr))
}

/// Page `n` of those that are open, as it stands now, within what `cv` is clipped to.
fn page(hub: &Hub, n: usize, cv: &mut Canvas, f: &Typography, old: &Fonts, now: Instant) {
    let o = &hub.open[n];
    let t = tones(&o.scr);
    let front = n + 1 == hub.open.len();
    let pen = hub.pen(f, n, now);
    let off = o.list.shown();
    let id = o.scr.app().unwrap_or("");
    // (softly out of sight at both ends; the caret of a name that is typed is over that)
    let draw = |cv: &mut Canvas| {
        if let Some(shop) = &o.page.shop {
            return pen.shop(cv, t, shop, id, off);
        }
        let soft = edges_of(hub, n).under(cv);
        cv.fill(cv.clip(), t.page);
        pen.page(cv, t, &o.page, off);
        soft.lay(cv);
    };
    match hub.typing.as_ref().filter(|q| front && !q.done) {
        Some(q) => {
            q.field.dark(t.dark());
            q.field.on(t.page);
            q.field.around(cv, f, &q.text, draw);
        }
        None => draw(cv),
    }
    if let Some(foot) = &o.page.foot {
        pen.foot(cv, t, foot);
    }
    if n > 0 && o.page.shop.is_none() {
        kit::back(cv, t, pages::BACK, pen.touch.of(&Hit::Back));
    }
    if let Some(typing) = hub.typing.as_ref().filter(|t| front && t.keys.in_view()) {
        if o.page.shop.is_some() {
            draw::ends(cv, t, typing.keys.top());
        }
        if t.dark() { typing.keys.draw_dark(cv, old) } else { typing.keys.draw(cv, old) }
    }
}

/// Where on the page in front something is that a finger is on, or was.
fn rooms(hub: &Hub, f: &Typography, now: Instant, pressed: &[Hit]) -> Vec<Rect> {
    let o = hub.top();
    let n = hub.open.len() - 1;
    let mut all = hub.pen(f, n, now).rooms(&o.page, o.list.shown(), &edges_of(hub, n), &draw::Moves::default(), pressed);
    all.extend(back_room(pressed));
    all
}
fn back_room(keys: &[Hit]) -> Option<Rect> {
    let [x, y, w, h] = pages::BACK;
    keys.contains(&Hit::Back).then(|| st::rect(x - 12.0, y - 12.0, w + 24.0, h + 24.0))
}

/// What a frame changed on the glass.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Shown {
    Nothing,
    All,
    Part(Rect),
    /// Only what lives by itself, at a pace of its own.
    Film(Rect),
}

/// All that says how the page under the one in front looks: which it is, how far down, as of when, in which light.
type Under = (usize, i32, u32, bool);

/// A page on its way over another, and what the next frame has to draw.
struct Show {
    pages: Pages<Under>,
    /// How far down the page that will be there in the end is on its picture.
    off: f32,
    /// Under the box that asks lies the picture of the page as it stands there (`pages.under`).
    under: bool,
    dirty: bool,
    /// Where something moved in the last frame: it is drawn once more, at rest.
    rooms: Vec<Rect>,
    /// The box that asks moves; something on the page lives by itself, and is drawn again at this moment.
    asks: bool,
    lives: bool,
    live: Instant,
}

/// What every picture of a page is drawn with.
type Pens<'a> = (&'a Typography, &'a Fonts);

impl Show {
    fn new() -> Show {
        Show { pages: Pages::begin(), off: 0.0, under: false, dirty: true, rooms: Vec::new(), asks: false, lives: false, live: Instant::now() }
    }

    /// The page under the one in front, as it is now.
    fn under_of(hub: &Hub) -> Option<(usize, Under)> {
        let n = hub.open.len().checked_sub(2)?;
        Some((n, (n, fp::px(hub.open[n].list.shown()), hub.laid, kit::dark())))
    }
    /// While nothing moves: a part of the page under the one in front, so that a finger that swipes back need not wait for it. True: there may be
    /// more to be drawn.
    fn rehearse(&mut self, hub: &Hub, (f, old): Pens, now: Instant) -> bool {
        let Some((n, what)) = Show::under_of(hub).filter(|_| hub.question.is_none() && !hub.is_typing()) else { return false };
        self.pages.ahead(what, |c| page(hub, n, c, f, old, now))
    }

    /// Another page comes, or the one in front goes (`c`: the glass).
    fn goes(&mut self, hub: &mut Hub, ask: Ask, c: &Canvas, (f, old): Pens, now: Instant) {
        self.dirty = true;
        match ask {
            Ask::Open(scr) => {
                hub.push(scr, now);
                if !kit::still() {
                    self.pages.opens(c, now, |c| page(hub, hub.open.len() - 1, c, f, old, now));
                    self.off = hub.top().list.shown();
                }
                self.under = false;
            }
            Ask::Back if hub.open.len() > 1 && kit::still() => {
                hub.pop(now);
                hub.closed(now);
            }
            Ask::Back if hub.open.len() > 1 => {
                self.takes(hub, c, (f, old), now);
                self.leaves(hub, 0.0, (f, old), now);
            }
            Ask::Back => {}
        }
    }
    /// The page in front is about to go off the one under it.
    fn takes(&mut self, hub: &mut Hub, c: &Canvas, (f, old): Pens, now: Instant) {
        let pressed: Vec<Hit> = hub.touch.alive().cloned().collect();
        hub.lets_go(now);
        let Some((n, what)) = Show::under_of(hub) else { return };
        self.off = hub.top().list.shown();
        let hub = &*hub;
        // (what a finger was on is drawn again, at rest)
        let rest = |c: &mut Canvas| {
            for part in rooms(hub, f, now, &pressed) {
                c.set_clip(part);
                page(hub, n + 1, c, f, old, now);
            }
        };
        let glass = (!std::mem::take(&mut self.under)).then_some(c);
        self.pages.takes(glass, rest, what, |c| page(hub, n, c, f, old, now), now);
    }
    /// The page in front is none any more, and goes.
    fn leaves(&mut self, hub: &mut Hub, speed: f32, (f, old): Pens, now: Instant) {
        let typed = hub.is_typing();
        hub.pop(now);
        if typed {
            // (what was typed on it is what the page under it says)
            page(hub, hub.open.len() - 1, &mut self.pages.under, f, old, now);
        }
        self.off = hub.top().list.shown();
        self.pages.leaves(speed, now);
        self.dirty = true;
    }
    /// It is where it went: whether it came.
    fn there(&mut self, hub: &mut Hub, came: Option<bool>, now: Instant) {
        let Some(came) = came else { return };
        // (its signs move now that they are to be seen)
        if came { hub.came(now) } else { hub.closed(now) }
        self.dirty = true;
    }

    /// What a finger does. True: it was a swipe, or caught a page that comes, and is nobody else's. It is a swipe from the glass's left edge at
    /// once, and from anywhere else once it goes clearly across, unless what it is on takes it sideways itself; until that is known the
    /// page has it: what scrolls scrolls, what is touched is touched. (`c`: the glass.)
    fn touched(&mut self, hub: &mut Hub, c: &Canvas, pens: Pens, Touched { kind, x, y, t_us }: Touched, now: Instant) -> bool {
        match kind {
            TOUCH_DOWN => {
                let may = hub.open.len() > 1 && hub.question.is_none() && (x < back::edge() || !hub.takes_sideways(x, y));
                self.pages.down(x, y, t_us, may)
            }
            TOUCH_MOVE => match self.pages.moved(x, y, t_us) {
                Swipe::Not => false,
                Swipe::Begins(at) => {
                    self.takes(hub, c, pens, now);
                    self.pages.hold(at);
                    true
                }
                Swipe::Goes => true,
            },
            TOUCH_UP => {
                let Some((leaves, speed)) = self.pages.up(x, y, t_us) else { return false };
                if leaves {
                    self.leaves(hub, speed, pens, now);
                } else {
                    self.pages.stays(speed, now);
                }
                true
            }
            _ => false,
        }
    }

    /// Draw what is to be seen at `now`.
    fn frame(&mut self, hub: &mut Hub, c: &mut Canvas, f: &Typography, old: &Fonts, now: Instant) -> Shown {
        c.reset_clip();
        let (all, moves, ask) = hub.step(f, !self.pages.on_its_way(), now);
        if let Some(ask) = ask {
            self.goes(hub, ask, c, (f, old), now);
        }
        (self.asks, self.lives) = (false, false);
        if let Some(q) = &mut hub.question {
            self.asks = q.ask.step(now);
            if q.ask.gone() {
                hub.answered(now);
                self.dirty = true;
            }
        }
        let came = self.pages.step(now);
        self.there(hub, came, now);
        if let Some(comes) = self.pages.comes() {
            // what moves on the page that will be there in the end (the battery fills), and how far a finger has scrolled it already
            let (n, o) = (hub.open.len() - 1, hub.top());
            let (off, to) = (o.list.shown(), self.pages.last());
            if fp::px(off) != fp::px(self.off) {
                page(hub, n, to, f, old, now);
            } else if comes {
                for part in hub.pen(f, n, now).rooms(&o.page, off, &edges_of(hub, n), &moves, &[]) {
                    to.set_clip(part);
                    page(hub, n, to, f, old, now);
                }
                to.reset_clip();
            }
            self.off = off;
            self.pages.draw(c);
            if let Some(q) = &hub.question {
                q.ask.draw(c, f);
            }
            return Shown::All;
        }
        let n = hub.open.len() - 1;
        if let Some(q) = &hub.question {
            // the page stands still under the box
            if !std::mem::replace(&mut self.under, true) {
                self.pages.have();
                self.pages.spoilt();
                page(hub, n, &mut self.pages.under, f, old, now);
                self.dirty = true;
            } else if !hub.keys.is_empty() {
                // (the key that brought it comes back under it: it would jump when the box has gone)
                for part in rooms(hub, f, now, &hub.keys) {
                    self.pages.under.set_clip(part);
                    page(hub, n, &mut self.pages.under, f, old, now);
                }
                self.pages.under.reset_clip();
                self.dirty = true;
            }
            if !std::mem::take(&mut self.dirty) && !self.asks {
                return Shown::Nothing;
            }
            q.ask.draw_over(&self.pages.under, c, f);
            return Shown::All;
        }
        self.under = false;
        let o = hub.top();
        let pen = hub.pen(f, n, now);
        let soft = edges_of(hub, n);
        let mut rooms = pen.rooms(&o.page, o.list.shown(), &soft, &moves, &hub.keys);
        rooms.extend(back_room(&hub.keys));
        let (mut live, often) = pen.lively(&o.page, o.scr.app().unwrap_or(""), o.list.shown(), &soft);
        live.extend(hub.typing.iter().filter(|t| !t.done).flat_map(|t| t.field.lives(&t.text)));
        self.lives = !live.is_empty();
        if std::mem::take(&mut self.dirty) || all {
            page(hub, n, c, f, old, now);
            (self.rooms, self.live) = (rooms, now + often);
            return Shown::All;
        }
        let mut parts = std::mem::replace(&mut self.rooms, rooms.clone());
        parts.extend(rooms);
        let film = parts.is_empty();
        if self.lives && now >= self.live {
            parts.extend(live);
            self.live = now + often;
        }
        let mut shown: Option<Rect> = None;
        for part in parts {
            c.set_clip(part);
            page(hub, n, c, f, old, now);
            shown = Some(shown.map_or(part, |s| s.union(part)));
        }
        c.reset_clip();
        shown.map_or(Shown::Nothing, if film { Shown::Film } else { Shown::Part })
    }

    /// How long until the next frame.
    fn wait(&self, hub: &Hub) -> Duration {
        if self.dirty || self.pages.wants(violet::frame::time()) || self.asks || !self.rooms.is_empty() || hub.moving() {
            return violet::frame::due();
        }
        let live = if self.lives && !self.pages.on_its_way() { self.live.saturating_duration_since(Instant::now()) } else { Duration::MAX };
        hub.due().min(live)
    }
}

/// What a finger does.
#[derive(Clone, Copy)]
struct Touched {
    kind: u16,
    x: f32,
    y: f32,
    t_us: u64,
}

fn main() {
    // (its pages are drawn for the dark too)
    fp::look::dark_too();
    fp::look::by_day();
    let mut scr = Screen::open().expect("display");
    let events = violet::events().expect("input");
    let f = Typography::load();
    let old = Fonts::load();
    let mut c = scr.canvas();
    let mut hub = Hub::new(facts::Sources::read(), violet::frame::time());
    hub.asked(violet::frame::time());
    let mut show = Show::new();
    let (mut active, mut rehearses) = (true, false);
    // the next frame was said to be due as the loop went to sleep (`due` says "now" once for each)
    let mut said = false;
    println!("myviolet: ready");
    loop {
        let now = violet::frame::time();
        // (while a page is on its way, or a finger scrolls one: on the panel's grid, however many touches came since the last frame)
        let goes = show.pages.on_its_way() || hub.top().list.tracking();
        let early = if active && goes && !std::mem::take(&mut said) { violet::frame::due() } else { Duration::ZERO };
        if active && early.is_zero() {
            if let Some(t) = hub.typing.as_mut() {
                let (pressed, redraw) = t.keys.tick();
                show.dirty |= redraw || !pressed.is_empty();
                hub.write(pressed, now);
            }
            show.dirty |= hub.name_moves();
            match show.frame(&mut hub, &mut c, &f, &old, now) {
                Shown::All => scr.show_all(&c),
                Shown::Part(r) => scr.show(&c, r),
                Shown::Film(r) => {
                    violet::frame::paced();
                    scr.show(&c, r);
                }
                Shown::Nothing => {}
            }
            hub.leads_out();
            // (what the phone says is asked for while nothing moves; and the page under this one is drawn ahead, a part a turn)
            rehearses = false;
            if !show.pages.on_its_way() && !hub.moving() && hub.question.is_none() && !hub.is_typing() {
                show.dirty |= hub.look(now);
                rehearses = !show.dirty && show.rehearse(&hub, (&f, &old), now);
            }
        }
        let wait = if !active { Duration::from_secs(60) } else if !early.is_zero() { early } else if rehearses { Duration::ZERO } else { show.wait(&hub) };
        said = wait.is_zero() && !rehearses;
        let mut next = match events.recv_timeout(wait) {
            Ok(e) => Some(e),
            Err(RecvTimeoutError::Timeout) => None,
            Err(_) => return,
        };
        while let Some(e) = next {
            next = events.try_recv().ok();
            let now = violet::frame::time();
            if e.kind == device::TOP {
                hub.edge(now);
                show.dirty = true;
            } else if e.kind == device::LIFECYCLE && e.value == device::FOCUS_LOST {
                active = false;
                hub.lets_go(now);
                show.pages.cancel();
                let came = show.pages.stop();
                show.there(&mut hub, came, now);
            } else if e.focus_gained() && e.code == FLIES {
                // it looks as it was left, and stands so on its phone before its window lands there; everything else is read when that has
                active = true;
                show.dirty |= hub.comes_back(now);
            } else if e.focus_gained() {
                // (also when light and dark pages change while it is in front)
                active = true;
                fp::refresh();
                // (first which version is here now: what is seen is how that one looks)
                hub.read(now);
                hub.comes_back(now);
                hub.asked(now);
                show.under = false;
                show.dirty = true;
            } else if !active {
                continue;
            } else if matches!(e.kind, TOUCH_DOWN | TOUCH_MOVE | TOUCH_UP) {
                let t_us = scroll::stamp(e.t_us, Instant::now());
                let (x, y) = (e.x as f32 / SCALE, e.y as f32 / SCALE);
                if show.touched(&mut hub, &c, (&f, &old), Touched { kind: e.kind, x, y, t_us }, now) {
                    continue;
                }
                let typing = hub.is_typing();
                if let Some(ask) = hub.touched(&f, e.kind, x, y, t_us, now) {
                    show.goes(&mut hub, ask, &c, (&f, &old), now);
                }
                // (a name is typed, or was; a list goes with the finger)
                show.dirty |= typing || hub.is_typing() || hub.top().list.tracking() || hub.question.is_some();
            } else if let Some(key) = keyboard::from_event(&e) {
                hub.write(vec![key], now);
                show.dirty = true;
            }
        }
    }
}

#[cfg(test)]
mod tests;
