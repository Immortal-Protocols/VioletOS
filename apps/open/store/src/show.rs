//! How the App Store's pages are drawn and move (companion/mac/taste/os-store/v11, book.js and store.js). What stands still is drawn
//! as it is. What moves is put together, frame for frame, from the pictures of the two pages it goes between, each of them
//! drawn once: the categories side by side under a finger, what lies behind the phone key, a page that opens out of what was
//! touched. The name, the round keys and the row with the search and the kinds stand over the first pages (head.rs), whatever goes on under them. A key under a finger, and one
//! that fetches something with the picture that comes into focus over it, are drawn again by themselves, and nothing else is: so they answer
//! at once. Every movement hangs on a spring that does not swing and is worked out for the frame's own instant, so any of them can be turned
//! round wherever it is.
use crate::head;
use crate::front::{Ask, Front, Hit, Own, Page, Phone, Scr, RISE_FROM, SIGNS};
use crate::Store;
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};
use violet::{
    device::{self, TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP},
    faceplate::{self as fp, back, edges, scroll, spring::{spring, Motion}, studio as st, tokens::Spring, touch::Pressed, Typography, SCALE},
    keyboard,
    shop::{
        arrival, meter,
        page::{self, Pen},
        pages,
        parts::{self as p, Says, INK, SOFT_TILE, X},
        pics::{self, Picture},
        ready::Ready,
        turn::{self, ramp, Edge, Origin, Slide, Window},
    },
    Canvas, Color, Fonts, Rect, Screen,
};

/// A page opens out of what was touched and goes back into it by its key; the search; what is behind the phone key; a row that closes.
const OPENS: Spring = spring(0.42, 1.0);
const CLOSES: Spring = spring(0.38, 1.0);
const SEARCH: Spring = spring(0.35, 1.0);
const BEHIND: Spring = spring(0.42, 1.0);
const ROW: Spring = spring(0.34, 1.0);
/// What is carried by whole pixels does not creep to its place: what has `far` points to go comes there by a pixel in every picture at the least (`Motion::advance_evenly`). So nothing on a page stands, and then goes on by one.
fn even(far: f32) -> f32 {
    30.0 / far
}
/// How far the search's shape goes, and what is behind the phone key; and a row that comes up over one that has closed.
const SHAPE: f32 = 250.0;
const PAGE: f32 = 360.0;
const UP: f32 = p::ROW_H + p::GAP;
/// A page that opens and the phone that flies to it are drawn between the pixels, and have as much as a screen to go: they are there within a third of one.
const CLOSE: f32 = 0.0004;
/// And one that goes back into the key with the plus: a third of a pixel is seen on the rim of a circle that small. A tenth is not.
const ON_KEY: f32 = 0.00008;
/// Violet's ring, the caret and the marker's signs are drawn again thirty times a second (the light in the ring needs it), as long as there is
/// one that moves.
const BREATH: Duration = Duration::from_micros(33_333);

/// (While a caret goes or comes, sooner.)
fn again(app: &Front) -> Duration {
    app.written().map_or(BREATH, |(field, ..)| field.wait().min(BREATH))
}

/// What the next frame has to show anew.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Moves {
    Nothing,
    /// Keys and rows under a finger, or a key that fetches something, with its picture.
    Keys,
    All,
}

/// A phone on its way: from where, and to where. (Its picture is as sharp at each end as it is there.)
struct Fly {
    from: Phone,
    to: Phone,
}
impl Fly {
    /// Between two that show the same application.
    fn between(from: Option<Phone>, to: Option<Phone>) -> Option<Fly> {
        from.zip(to).filter(|(from, to)| from.key == to.key).map(|(from, to)| Fly { from, to })
    }
}

/// One page on its way over another.
enum Way {
    /// From the right, or back to it: it came out of nothing on the page under it; or a finger swipes it back, whatever it came out of, one to
    /// one, as every page on the phone (turn.rs `Edge`).
    Side(Slide),
    /// Out of what was touched, or back into it. `full`: it is the picture alone. `plus`: that is the key with the plus, which stays where it is and is
    /// drawn over it.
    Out { p: Motion, by: Spring, from: Origin, fly: Option<Fly>, full: bool, plus: bool },
}
impl Way {
    /// Whether the page comes, or goes.
    fn comes(&self) -> bool {
        match self {
            Way::Side(slide) => slide.comes(),
            Way::Out { p, .. } => p.target > 0.5,
        }
    }
}

/// What is not on a page because it is on its way over it: the phone of an application; the key with the plus.
#[derive(Clone, Copy, Default)]
struct Gone<'a> {
    phone: Option<&'a str>,
    plus: bool,
}

/// One of the first pages as a picture: which, how far down, and as of when.
type Sheet = (Scr, i32, u32);
/// How what lies over the first pages stands: how far the search is open, what it found is there, and one is behind the phone key (0 to 1); and how far what is under it
/// is scrolled.
type Stands = [f32; 4];
/// All that says how the page under the one in front looks: how many are open, which it is, how far down, as of when, in which light, and how
/// what lies over it stands.
type Under = (usize, Scr, i32, u32, bool, [bool; 3]);

pub struct Show {
    /// The page that goes over the other, and the other. They are made on a thread of their own while the first page is drawn (`have`):
    /// nine megabytes that nobody has touched yet take a phone as long as that page.
    a: Canvas,
    b: Canvas,
    /// The page under the one in front, drawn while nothing moves (`ahead`): a finger that swipes back finds it there.
    c: Canvas,
    ready: Ready<Under>,
    made: Option<std::thread::JoinHandle<[Canvas; 3]>>,
    holds: [Option<Sheet>; 2],
    way: Option<Way>,
    /// How far down the two pages are that it leads between, as they are drawn; and how far it was when a finger took it.
    offs: [f32; 2],
    taken: f32,
    /// 0 to 1: the search's field, what it found in the place of a category, what is behind the phone key.
    open: Motion,
    finds: Motion,
    behind: Motion,
    /// A finger that may swipe the page in front back; and whether it does (`Way::Side` goes with it).
    edge: Option<Edge>,
    drawn: bool,
    glide: Option<(f32, f32, Instant)>,
    last: Option<Instant>,
    /// The page under a question is drawn already, as of this version; and the box still moves.
    asked: Option<u32>,
    /// The page under the box was taken from the glass, with what a finger had just pressed.
    pressed: bool,
    asking: bool,
    /// The page in front stands on the screen as it is; and where on it something was larger or darker in the last frame.
    lives: bool,
    rooms: Vec<Rect>,
    /// A finger did something to a key or a row, or they still move.
    pub touched: bool,
    /// Where a phone on its way was drawn last, when the page it goes to stood already.
    flew: Option<Rect>,
    /// What was there before something was laid over it (turn.rs `laid`).
    was: Vec<Color>,
    /// The moment of the picture a finger that goes had the page in last.
    seen: Option<Instant>,
    /// Something is to be shown that has not been.
    pub dirty: bool,
    /// The words a key has gone between where nobody saw it (`rehearse`), and how many bands of a page were drawn there.
    known: Vec<(String, String)>,
    bands: usize,
}
/// A page is rehearsed in so many bands, one a turn: a finger that comes meanwhile waits for one of them at the most.
const BANDS: usize = 8;

fn between(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
fn on(b: bool) -> f32 {
    if b { 1.0 } else { 0.0 }
}

impl Show {
    pub fn new() -> Show {
        let still = Motion::at(0.0);
        Show {
            a: Canvas::new(0, 0),
            b: Canvas::new(0, 0),
            c: Canvas::new(0, 0),
            ready: Ready::default(),
            made: Some(std::thread::spawn(three)),
            holds: [None; 2],
            way: None,
            offs: [0.0; 2],
            taken: 0.0,
            open: still,
            finds: still,
            behind: still,
            edge: None,
            drawn: false,
            glide: None,
            last: None,
            asked: None,
            pressed: false,
            asking: false,
            lives: false,
            rooms: Vec::new(),
            touched: false,
            flew: None,
            was: Vec::new(),
            known: Vec::new(),
            bands: 0,
            seen: None,
            dirty: true,
        }
    }

    /// Everything is where it is going, at once.
    pub fn settle(&mut self, app: &mut Front) {
        let on = |b: bool| if b { 1.0 } else { 0.0 };
        app.stands(app.scr());
        if app.find.up { app.find.keyboard.stand() } else { app.find.keyboard.advance(Instant::now() + Duration::from_secs(9)) }
        self.way = None;
        (self.edge, self.drawn) = (None, false);
        self.glide = None;
        self.open.set(on(app.find.open));
        self.finds.set(on(app.finding()));
        self.behind.set(on(app.behind));
        self.holds = [None; 2];
        self.dirty = true;
    }

    /// Whether anything is on its way: the next frame is wanted then.
    pub fn moving(&self, app: &Front) -> bool {
        self.dirty
            || self.way.is_some() && !self.drawn
            || self.glide.is_some()
            || [&self.open, &self.finds, &self.behind].iter().any(|m| m.moving())
            || app.shop.moving()
            || app.phone.moving()
            || app.list_ref().moving()
            || app.opens.moving()
            || app.find.keyboard.moving()
            || app.question.is_some() && self.asking
            || app.closes.is_some() && app.question.as_ref().is_none_or(|(_, q)| q.falls())
            || !app.rose.is_empty()
            || self.touched
            || app.stars.moving()
            || app.flows()
            || app.question.is_none() && app.then.is_some()
    }

    // ------------------------------------------------------------ one frame

    fn have(&mut self) {
        if let Some(all) = self.made.take() {
            [self.a, self.b, self.c] = all.join().unwrap_or_else(|_| three());
        }
        let dark = fp::look::exchanged();
        self.c.in_the_dark(dark);
        let was = [self.a.in_the_dark(dark), self.b.in_the_dark(dark)];
        if was != [dark; 2] {
            self.holds = [None, None];
        }
    }

    /// Draw what is to be seen at `now`; where something changed since the last frame, or None.
    pub fn frame(&mut self, app: &mut Front, c: &mut Canvas, f: &Typography, fonts: &Fonts, now: Instant) -> Option<Rect> {
        let whole = c.bounds();
        c.in_the_dark(fp::look::exchanged());
        let moves = meter::part("step", || self.step(app, f, now));
        if moves == Moves::Nothing {
            return None;
        }
        let mut flew = self.flew.take();
        if self.way.is_some() {
            self.lives = false;
            if self.follow(app, f, fonts) {
                flew = None;
            }
            return Some(self.between(app, c, f, fonts, flew));
        }
        if app.question.is_some() {
            let stands = std::mem::take(&mut self.lives);
            self.question(app, c, f, fonts, stands);
            return Some(whole);
        }
        self.asked = None;
        if moves == Moves::Keys && self.lives {
            // (what comes goes on slowly: in many a frame nothing of it is another than in the one before)
            return Some(meter::part("keys", || self.again(app, c, f, fonts))).filter(|part| !part.is_empty());
        }
        meter::part("whole", || self.live(app, c, f, fonts));
        (self.lives, self.rooms) = (true, self.rooms_of(app, f));
        Some(whole)
    }

    /// The page that is on its way over the other; where something changed. `flew`: the page stood already in the last frame, and
    /// there its phone was.
    fn between(&mut self, app: &Front, c: &mut Canvas, f: &Typography, fonts: &Fonts, flew: Option<Rect>) -> Rect {
        self.have();
        let whole = c.bounds();
        match &self.way {
            Some(Way::Side(slide)) => turn::compose(c, &self.a, &self.b, slide.x.value.clamp(0.0, violet::W as f32)),
            Some(way @ Way::Out { p, fly: Some(fly), full, .. }) => {
                let p = p.value.clamp(0.0, 1.0);
                let [x, y, w] = std::array::from_fn(|i| between(fly.from.at[i], fly.to.at[i], p));
                let blur = between(fly.from.blur, fly.to.blur, p);
                let (by, there) = (pics::body(w) + 1.0, turn::there(p));
                let at = st::rect(x - by, y - by, w + 2.0 * by, pics::tall(w) + 2.0 * by);
                let key = |c: &mut Canvas| round_key(c, [X, p::DISC_Y], if *full { "x" } else { "left" }, app.press.of(&Hit::Back), ramp(p, 0.5, 0.9));
                if there >= 1.0 {
                    // only the phone goes on, and its key comes
                    let part = flew.map_or(whole, |was| was.union(at).union(st::rect(X, p::DISC_Y, 44.0, 44.0)));
                    c.set_clip(part);
                    c.copy_rows(&self.a, part.y0, part.y1);
                    phone(app, c, &fly.to.key, [x, y, w], blur);
                    key(c);
                    c.reset_clip();
                    self.flew = Some(at);
                    return part;
                }
                turn::fade(c, &self.a, &self.b, p);
                phone(app, c, &fly.to.key, [x, y, w], blur);
                // (what lies over the page it leaves lies over it as well, as long as that page is to be seen)
                let under = at.y0 < fp::px(head::LOW + edges::RUN);
                if under && app.stack.len() == way.comes() as usize {
                    let mut was = std::mem::take(&mut self.was);
                    turn::laid(c, &mut was, at, 1.0 - there, |c| over(app, c, f, fonts, self.stand(app), true));
                    self.was = was;
                }
                key(c);
            }
            Some(Way::Out { p, plus: true, .. }) => {
                let p = p.value.clamp(0.0, 1.0);
                Window::key(plus(app), p).draw(c, &self.a, &self.b);
                sign(c, "plus", [PLUS_X, p::DISC_Y], app.press.of(&Hit::Plus), Window::sign_of_key(p));
            }
            Some(Way::Out { p, from, .. }) => Window::page(*from, p.value.clamp(0.0, 1.0)).draw(c, &self.a, &self.b),
            None => {}
        }
        whole
    }
    /// The page that will be there in the end is scrolled while it is on its way: it is drawn as far down as it is, and what flies
    /// goes with it. True when it was.
    fn follow(&mut self, app: &Front, f: &Typography, fonts: &Fonts) -> bool {
        self.have();
        let Some(comes) = self.way.as_ref().filter(|_| !self.drawn).map(Way::comes) else { return false };
        let (n, off) = (if comes { 0 } else { 1 }, app.list_ref().shown());
        let by = off - self.offs[n];
        if fp::px(off) == fp::px(self.offs[n]) {
            return false;
        }
        self.offs[n] = off;
        let (mut gone, mut key) = (None, false);
        if let Some(Way::Out { from, fly, plus, .. }) = &mut self.way {
            key = *plus;
            if !comes {
                from.at[1] -= by;
            }
            if let Some(fly) = fly {
                if comes { fly.to.at[1] -= by } else { fly.from.at[1] -= by }
                gone = Some(fly.to.key.clone());
            }
        }
        if comes { still(app, &mut self.a, f, fonts, app.scr(), off, false, gone.as_deref()) } else { self.under(app, f, fonts, (app.scr(), off), Gone { phone: gone.as_deref(), plus: key }) }
        true
    }

    /// Everything that moves goes on to `now`.
    fn step(&mut self, app: &mut Front, f: &Typography, now: Instant) -> Moves {
        app.now = now;
        self.last = Some(now);
        let on = |b: bool| if b { 1.0 } else { 0.0 };
        for (m, to) in [(&mut self.open, on(app.find.open)), (&mut self.finds, on(app.finding())), (&mut self.behind, on(app.behind))] {
            if m.target != to {
                if app.still { m.set(to) } else { m.to(to, m.velocity) }
                self.dirty |= app.still;
            }
        }
        // the pages one goes between (a finger may hold them: then they are where it was at this picture's own moment)
        let mut goes = false;
        if let (true, Some(Way::Side(slide)), Some(edge)) = (self.drawn, &mut self.way, &self.edge) {
            if let Some(at) = edge.shown(now) {
                slide.x.set(at.max(self.taken).min(violet::W as f32));
                (self.dirty, goes) = (true, !edge.rests(now));
                self.seen = goes.then_some(now);
            }
        }
        if let Some(way) = self.way.as_mut().filter(|_| !self.drawn) {
            let there = match way {
                Way::Side(s) => {
                    s.x.advance(now);
                    !s.x.moving()
                }
                Way::Out { p, by, plus, .. } => {
                    p.advance(now, by, if *plus { ON_KEY } else { CLOSE });
                    !p.moving()
                }
            };
            if there {
                self.arrive();
            }
            self.dirty = true;
        }
        let mut other = std::mem::replace(&mut self.dirty, goes);
        for strip in [&mut app.shop, &mut app.phone] {
            other |= strip.moving() || strip.held();
            strip.advance(now);
        }
        for (m, by, far) in [(&mut self.finds, &SEARCH, SHAPE), (&mut self.behind, &BEHIND, PAGE)] {
            other |= m.moving();
            m.advance_evenly(now, by, even(far));
        }
        if self.way.is_some() || self.behind.moving() || app.shop.moving() || app.shop.held() {
            app.signs_stand();
        }
        if let Some((_, ask)) = &mut app.question {
            // (once more when it has come to rest)
            let was = std::mem::replace(&mut self.asking, ask.step(now));
            other |= was || self.asking;
            if ask.gone() {
                app.question = None;
                other = true;
            }
        }
        // (as long as the box stands over the page nothing moves under it)
        if let Some(row) = app.closes.as_mut().filter(|_| app.question.as_ref().is_none_or(|(_, q)| q.falls())) {
            other = true;
            row.gone.aim(1.0);
            row.gone.advance_evenly(now, &ROW, even(UP));
            if !row.gone.moving() {
                app.closes = None;
                app.changed();
                app.fit(f);
            }
        }
        if !app.rose.is_empty() {
            // (once more when all have come)
            other = true;
            if !app.coming() {
                app.rose.clear();
            }
        }
        if let Some((from, to, at)) = self.glide {
            let t = if app.still { 1.0 } else { (now.saturating_duration_since(at).as_secs_f32() / 0.45).min(1.0) };
            app.list().set(from + (to - from) * fp::spring::ease(t));
            self.glide = (t < 1.0).then_some((from, to, at));
            other = true;
        }
        if app.list_ref().moving() {
            app.list().step(now);
            other = true;
        }
        other |= app.rows_go_on(f, now);
        app.fading.see(app.row_pressed());
        // (on a page that is on its way its keys are part of its picture)
        let flows = self.way.is_none() && meter::part("flow", || app.flow(now));
        let (pressed, still) = (app.press.step(now), std::mem::replace(&mut self.touched, false));
        self.touched = pressed || flows || app.fading.moving() || app.stars.moving();
        other |= self.open.moving() || app.find.keyboard.moving();
        if self.open.moving() {
            self.open.advance_evenly(now, &SEARCH, even(SHAPE));
        }
        app.find.keyboard.advance(now);
        match (other, still || self.touched) {
            (true, _) => Moves::All,
            (_, true) => Moves::Keys,
            _ => Moves::Nothing,
        }
    }

    // ------------------------------------------------------------ a finger on a key

    /// Where on the page in front something is drawn otherwise than in the frame before, or than at rest because of a finger.
    fn rooms_of(&self, app: &Front, f: &Typography) -> Vec<Rect> {
        let page = app.page(f, app.scr());
        let mut out = pen(app, f, true, |pen| pen.touched(&page, app.list_ref().shown(), Hit::Back));
        if app.stack.is_empty() {
            for hit in [Hit::Back, Hit::Phone, Hit::Plus, Hit::Glass, Hit::Cross].into_iter().filter(|h| !app.press.of(h).rests()) {
                out.extend(app.key_of(f, hit).map(page::room));
            }
        }
        out.extend(app.written().and_then(|(field, text, _)| field.covers(text)));
        out
    }
    /// Only that is drawn again, and what was so in the last frame; where that is.
    fn again(&mut self, app: &Front, c: &mut Canvas, f: &Typography, fonts: &Fonts) -> Rect {
        let now = self.rooms_of(app, f);
        let was = std::mem::replace(&mut self.rooms, now.clone());
        self.parts(app, c, f, fonts, now.into_iter().chain(was).collect())
    }
    /// These parts of the page in front, drawn again as they are now.
    fn parts(&self, app: &Front, c: &mut Canvas, f: &Typography, fonts: &Fonts, parts: Vec<Rect>) -> Rect {
        let (scr, off, first, glass) = (app.scr(), app.list_ref().shown(), app.stack.is_empty(), c.bounds());
        let page = app.page(f, scr);
        let mut all = Rect::new(0, 0, 0, 0);
        for part in parts.into_iter().map(|r| r.intersect(glass)).filter(|r| !r.is_empty()) {
            c.set_clip(part);
            if scr == Scr::Full {
                still(app, c, f, fonts, scr, off, true, None);
            } else {
                written(app, c, f, true, |c| pen(app, f, true, |pen| pen.page(c, &page, off, Hit::Back, (&[], 0.0))));
            }
            match scr {
                _ if first => over(app, c, f, fonts, self.stand(app), true),
                Scr::Address => app.link_keys.draw_grey(c, fonts),
                Scr::Full => {}
                _ => fp::home_indicator(c),
            }
            all = if all.is_empty() { part } else { all.union(part) };
        }
        c.reset_clip();
        all
    }

    // ------------------------------------------------------------ what stands still

    /// The page in front with all that lies on it, wherever the search, the categories and the phone key's page are on their way.
    fn live(&mut self, app: &Front, c: &mut Canvas, f: &Typography, fonts: &Fonts) {
        if app.stack.is_empty() {
            self.first(app, c, f, fonts);
        } else {
            still(app, c, f, fonts, app.scr(), app.list_ref().shown(), true, None);
        }
    }

    /// The first pages: a category, what was found, or what is behind the phone key, and what lies over them.
    fn first(&mut self, app: &Front, c: &mut Canvas, f: &Typography, fonts: &Fonts) {
        let all = [0, violet::H];
        let (b, found) = (self.behind.value, self.finds.value);
        if b > 0.0 && b < 1.0 {
            // the pages behind the phone key lie at the left of the others
            self.sheet(app, f, 0, side_by_side(true, app.phone.goal()));
            self.sheet(app, f, 1, if found > 0.0 { Scr::Found } else { Scr::Kind(app.shop.goal() as u8) });
            turn::beside(c, Some(&self.a), Some(&self.b), (violet::W as f32 * (1.0 - b)).round() as i32, all, st::GROUND);
        } else {
            let strip = if b >= 1.0 { &app.phone } else { &app.shop };
            let of = |n: usize| side_by_side(b >= 1.0, n);
            let (left, right, x) = strip.pair();
            if x != 0.0 {
                // (two beside each other are in different places: what was there stays there when a finger goes on to the next)
                self.sheet(app, f, left % 2, of(left));
                if let Some(right) = right {
                    self.sheet(app, f, right % 2, of(right));
                }
                let at = |n: usize| if n % 2 == 0 { &self.a } else { &self.b };
                turn::beside(c, Some(at(left)), right.map(at), (x * violet::W as f32).round() as i32, all, st::GROUND);
            } else if b <= 0.0 && found > 0.0 && found < 1.0 {
                self.sheet(app, f, 0, Scr::Kind(app.shop.goal() as u8));
                // (what comes up is somewhere else in every frame)
                if app.coming() {
                    self.holds[1] = None;
                }
                self.sheet(app, f, 1, Scr::Found);
                turn::change(c, &self.a, &self.b, found, (RISE_FROM * SCALE) as i32, [0, page_to(keys_at(app, self.stand(app))) as usize]);
            } else {
                let scr = if b <= 0.0 && found >= 1.0 { Scr::Found } else { of(left) };
                // (what is under the keyboard is not drawn)
                c.set_clip(Rect::new(0, 0, violet::W as i32, page_to(keys_at(app, self.stand(app)))));
                leaf(app, c, f, scr, true);
                c.reset_clip();
            }
        }
        over(app, c, f, fonts, self.stand(app), true);
    }

    /// How what lies over the first pages stands now.
    fn stand(&self, app: &Front) -> Stands {
        let [open, finds, behind] = [&self.open, &self.finds, &self.behind].map(|m| m.value.clamp(0.0, 1.0));
        [open, finds, behind, between(between(app.shop.down(), app.find.list.shown(), finds), app.phone.down(), behind)]
    }

    /// Have the picture of one of the first pages in place `n`: drawn when it is not there.
    fn sheet(&mut self, app: &Front, f: &Typography, n: usize, scr: Scr) {
        self.have();
        let holds = Some((scr, fp::px(app.down_of(scr)), app.version));
        if self.holds[n] == holds {
            return;
        }
        self.holds[n] = holds;
        let c = if n == 0 { &mut self.a } else { &mut self.b };
        leaf(app, c, f, scr, false);
    }

    // ------------------------------------------------------------ one page out of another

    /// `to` opens out of what was touched; or it comes from the right, where nothing was.
    /// What a phone does the first time takes many times as long: the program is read from storage page by page, every letter drawn. So
    /// it is done once where nobody sees it, as long as nothing moves, a small part a turn: on the first page, the page of an
    /// application; on that, its key through all it may say. False: there is nothing left to be done.
    pub fn rehearse(&mut self, app: &Front, f: &Typography, fonts: &Fonts) -> bool {
        self.have();
        if self.pressed && app.question.is_some() && self.way.is_none() && !self.moving(app) {
            self.pressed = false;
            self.under(app, f, fonts, (app.scr(), app.list_ref().shown()), Gone::default());
            return true;
        }
        if app.still || self.way.is_some() || self.moving(app) || app.question.is_some() {
            return false;
        }
        if let Some(n) = app.first_in_sight().filter(|_| self.bands < BANDS) {
            // (on the canvas of the page behind, which is drawn anew before it is seen again)
            self.holds[1] = None;
            let high = violet::H.div_ceil(BANDS) as i32;
            self.b.set_clip(Rect::new(0, self.bands as i32 * high, violet::W as i32, (self.bands as i32 + 1) * high));
            still(app, &mut self.b, f, fonts, Scr::App(n), 0.0, false, None);
            self.b.reset_clip();
            self.bands += 1;
            return true;
        }
        let Some(first) = app.says() else { return false };
        if app.shown().and_then(|a| app.pics.get(&a.key)).is_some_and(Picture::soften) {
            return true;
        }
        let words = [first.clone(), Says::word(if first.word == "Update" { "Updating" } else { "Installing" }), Says::word("Open")];
        let pair = |a: &Says, b: &Says| (a.word.clone(), b.word.clone());
        let Some(two) = words.windows(2).find(|w| !self.known.contains(&pair(&w[0], &w[1]))) else { return false };
        self.known.push(pair(&two[0], &two[1]));
        self.holds[1] = None;
        arrival::rehearse(&mut self.b, f, [84.0, 604.0, 268.0], &two[0], &two[1]);
        true
    }

    /// What a touch led to.
    pub fn leads(&mut self, app: &mut Front, f: &Typography, fonts: &Fonts, asked: Option<Ask>) {
        match asked {
            Some(Ask::Open(to, by)) => meter::part("opens", || self.opens(app, f, fonts, to, by)),
            Some(Ask::Close) if !app.stack.is_empty() => self.closes(app, f, fonts),
            Some(Ask::Behind(on)) => self.turns(app, f, on),
            Some(Ask::Glide(to)) => self.glide(app, to),
            _ => {}
        }
    }
    /// The box that held the rest is away: what was chosen in it is done now, for the page it lay on may go.
    pub fn after(&mut self, app: &mut Front, f: &Typography, fonts: &Fonts) {
        if let Some(hit) = app.then.take_if(|_| app.question.is_none()) {
            let asked = app.act(f, hit);
            self.dirty = true;
            self.leads(app, f, fonts, asked);
        }
    }

    pub fn opens(&mut self, app: &mut Front, f: &Typography, fonts: &Fonts, to: Scr, by: Hit) {
        self.finish(app);
        let (under, off) = (app.scr(), app.list_ref().shown());
        let from = meter::part("origin", || app.origin(f, under, off, by));
        app.pressed = None;
        // (the key with the plus is drawn as it is while the page comes out of it: it springs back, and does not jump)
        let plus = by == Hit::Plus;
        if !plus {
            app.press.rest();
        }
        meter::part("open", || app.open(f, to, Some(by)));
        meter::part("pictures", || app.pictures(f));
        if app.still {
            return self.arrive();
        }
        let fly = Fly::between(from.as_ref().and_then(|(_, small)| small.clone()), app.large(f, to, 0.0));
        meter::part("two", || self.two(app, f, fonts, (to, 0.0), (under, off), fly.as_ref(), plus));
        self.way = Some(match from {
            Some((from, _)) => {
                let mut p = Motion::at(0.0);
                p.to(1.0, 0.0);
                Way::Out { p, by: OPENS, from, fly, full: to == Scr::Full, plus }
            }
            _ => Way::Side(Slide::arrive(violet::W as f32, 0.0, app.time())),
        });
        self.dirty = true;
    }

    /// The page in front and the one under it as pictures, and the way back between them, all of it still to go (`p` 1). One that is
    /// not there yet turns round where it is.
    fn way_back(&mut self, app: &mut Front, f: &Typography, fonts: &Fonts) -> Way {
        match self.way.take() {
            Some(way) if way.comes() => return way,
            _ => self.finish(app),
        }
        let (scr, off) = (app.scr(), app.list_ref().shown());
        let n = app.stack.len();
        let (under, down) = if n >= 2 { (app.stack[n - 2].scr, app.stack[n - 2].scroll.shown()) } else { (app.first(), app.down_of(app.first())) };
        app.stands(under);
        let by = app.stack.last().and_then(|o| o.by);
        let (from, plus) = (by.and_then(|by| app.origin(f, under, down, by)), by == Some(Hit::Plus));
        let fly = Fly::between(from.as_ref().and_then(|(_, small)| small.clone()), app.large(f, scr, off));
        self.two(app, f, fonts, (scr, off), (under, down), fly.as_ref(), plus);
        match from {
            Some((from, _)) if !app.still => Way::Out { p: Motion::at(1.0), by: CLOSES, from, fly, full: scr == Scr::Full, plus },
            _ => Way::Side(Slide::leave(0.0, 0.0, app.time())),
        }
    }

    /// It goes back into what it came out of.
    pub fn closes(&mut self, app: &mut Front, f: &Typography, fonts: &Fonts) {
        if app.still {
            app.close(f);
            return self.finish(app);
        }
        let mut way = self.way_back(app, f, fonts);
        app.close(f);
        match &mut way {
            Way::Out { p, by, .. } => {
                *by = CLOSES;
                p.to(0.0, p.velocity);
            }
            Way::Side(slide) => *slide = Slide::leave(slide.x.value, 0.0, app.time()),
        }
        self.way = Some(way);
        self.dirty = true;
    }

    /// Another page is in front than on the screen (`c`), and nothing was touched for it: what is gone goes to the right, what is new
    /// comes from there.
    fn turned(&mut self, app: &mut Front, c: &Canvas, f: &Typography, fonts: &Fonts, pages: usize) {
        self.have();
        self.finish(app);
        if app.still {
            return;
        }
        let now = app.time();
        let front = (app.scr(), app.list_ref().shown());
        self.offs = [front.1; 2];
        self.way = Some(Way::Side(if app.stack.len() < pages {
            self.a.copy_rows(c, 0, violet::H as i32);
            self.under(app, f, fonts, front, Gone::default());
            Slide::leave(0.0, 0.0, now)
        } else {
            self.b.copy_rows(c, 0, violet::H as i32);
            still(app, &mut self.a, f, fonts, front.0, front.1, false, None);
            Slide::arrive(violet::W as f32, 0.0, now)
        }));
    }

    #[allow(clippy::too_many_arguments)]
    fn two(&mut self, app: &Front, f: &Typography, fonts: &Fonts, over: (Scr, f32), under: (Scr, f32), fly: Option<&Fly>, plus: bool) {
        self.have();
        let phone = fly.map(|f| f.to.key.as_str());
        still(app, &mut self.a, f, fonts, over.0, over.1, false, phone);
        self.under(app, f, fonts, under, Gone { phone, plus });
        self.offs = [over.1, under.1];
    }
    /// The page that lies under another one, as it stands there: a first page with all that lies over it.
    fn under(&mut self, app: &Front, f: &Typography, fonts: &Fonts, (scr, off): (Scr, f32), gone: Gone) {
        self.have();
        self.holds = [None; 2];
        let stands = self.stand(app);
        whole(app, &mut self.b, f, fonts, (scr, off), stands, gone);
    }

    /// Whatever is on its way is there now.
    fn finish(&mut self, app: &mut Front) {
        self.way = None;
        self.drawn = false;
        self.glide = None;
        if app.shop.moving() {
            app.shop.put(app.shop.goal());
        }
        if app.phone.moving() {
            app.phone.put(app.phone.goal());
        }
        let on = |b: bool| if b { 1.0 } else { 0.0 };
        self.finds.set(on(app.finding()));
        self.behind.set(on(app.behind));
        self.holds = [None; 2];
        self.dirty = true;
    }

    /// Behind the phone key, or back.
    pub fn turns(&mut self, app: &mut Front, f: &Typography, on: bool) {
        if !self.behind.moving() {
            self.finish(app);
        }
        app.go_behind(f, on);
        self.drawn = false;
        self.dirty = true;
    }

    // ------------------------------------------------------------ a finger that swipes back

    /// Whether there is something to go back to: from a page, from behind the phone key, from the search.
    pub fn may_go_back(&self, app: &Front) -> bool {
        self.below(app).is_some()
    }
    /// What lies under what is in front: the page, how far down it is, and how what lies over it stands.
    fn below(&self, app: &Front) -> Option<(Scr, f32, [bool; 3])> {
        let first = |scr: Scr, stands| Some((scr, app.down_of(scr), stands));
        match app.stack.len() {
            0 if app.find.open || app.behind => first(Scr::Kind(app.shop.goal() as u8), [false; 3]),
            0 => None,
            1 => first(app.first(), [app.find.open, app.finding(), app.behind]),
            n => Some((app.stack[n - 2].scr, app.stack[n - 2].scroll.shown(), [false; 3])),
        }
    }
    fn what(app: &Front, (scr, off, stands): (Scr, f32, [bool; 3])) -> Under {
        (app.stack.len(), scr, fp::px(off), app.version, fp::look::exchanged(), stands)
    }
    /// While nothing moves: a part of what lies under what is in front, so that a finger that swipes back need not wait for it. True: there may be
    /// more of it.
    pub fn ahead(&mut self, app: &mut Front, f: &Typography, fonts: &Fonts) -> bool {
        if self.way.is_some() || self.edge.is_some() || app.question.is_some() || self.moving(app) {
            return false;
        }
        let Some(under) = self.below(app) else { return false };
        let what = Show::what(app, under);
        if self.ready.has(&what) {
            return false;
        }
        self.have();
        app.stands(under.0);
        let app = &*app;
        self.ready.more(&mut self.c, what, |c| whole(app, c, f, fonts, (under.0, under.1), stood(under), Gone::default()))
    }

    /// What is in front is about to go to the right with a finger (`glass`: what is seen now). It is copied from there; what lies under it is
    /// drawn already.
    fn takes(&mut self, app: &mut Front, f: &Typography, fonts: &Fonts, glass: &Canvas) {
        let (now, pressed) = (app.time(), self.rooms_of(app, f));
        let between = [&self.behind, &self.finds].iter().any(|m| m.moving()) || app.shop.moving() || app.phone.moving();
        app.cancel_touch();
        // (nor does anything get lighter again: the same may stand on the page under it)
        app.press.rest();
        app.fading.clear();
        let Some(under) = self.below(app) else { return };
        self.have();
        let front = (app.scr(), app.list_ref().shown());
        let (mut from, mut both) = (0.0, false);
        match self.way.take() {
            // (still on its way in: both are pictures already)
            Some(Way::Side(slide)) if slide.comes() => (from, both) = (slide.x.value, true),
            // (it uncovers what is in front now)
            Some(Way::Side(_)) => std::mem::swap(&mut self.a, &mut self.b),
            None if self.lives && !between => {
                self.a.reset_clip();
                self.a.copy_rows(glass, 0, violet::H as i32);
                let stands = self.stand(app);
                for part in pressed {
                    self.a.set_clip(part);
                    whole(app, &mut self.a, f, fonts, front, stands, Gone::default());
                }
                self.a.reset_clip();
            }
            // (between two pages nothing of that is on the glass)
            _ => {
                self.finish(app);
                let stands = self.stand(app);
                whole(app, &mut self.a, f, fonts, front, stands, Gone::default());
            }
        }
        if !both {
            app.stands(under.0);
            let (what, app) = (Show::what(app, under), &*app);
            self.ready.whole(&mut self.c, what, |c| whole(app, c, f, fonts, (under.0, under.1), stood(under), Gone::default()));
            std::mem::swap(&mut self.b, &mut self.c);
        }
        self.ready.gone();
        (self.holds, self.offs, self.taken) = ([None; 2], [front.1, under.1], from);
        self.way = Some(Way::Side(Slide::arrive(from, 0.0, now)));
    }

    /// The finger goes: what is in front goes with it, and never further in than it was. Where it is, the next picture says (`step`).
    pub fn draw_back(&mut self, app: &mut Front, f: &Typography, fonts: &Fonts, glass: &Canvas) {
        if !std::mem::replace(&mut self.drawn, true) {
            self.takes(app, f, fonts, glass);
            if let Some(Way::Side(slide)) = &mut self.way {
                slide.x.set(self.taken);
            }
        }
        self.dirty = true;
    }

    /// A finger that has gone so far (device px), without one.
    #[cfg(test)]
    pub fn drawn_to(&mut self, app: &mut Front, f: &Typography, fonts: &Fonts, glass: &Canvas, at: f32) {
        self.draw_back(app, f, fonts, glass);
        if let Some(Way::Side(slide)) = &mut self.way {
            slide.x.set(at.max(self.taken).min(violet::W as f32));
        }
    }

    /// The finger lifts: it goes (`leave`), or comes back; `speed` in points a second.
    pub fn let_go(&mut self, app: &mut Front, f: &Typography, leave: bool, speed: f32) {
        (self.drawn, self.dirty) = (false, true);
        let Some(Way::Side(slide)) = &self.way else { return };
        // (as of the picture it was seen in last, or the next step is shorter than those before it: violet's shop/pages.rs)
        let (now, at) = (self.seen.take().unwrap_or(app.time()), slide.x.value);
        self.way = Some(Way::Side(if leave { Slide::leave(at, speed * SCALE, now) } else { Slide::arrive(at, speed * SCALE, now) }));
        // (felt as it passes its line, or as a short flick lets it go: violet's back.rs)
        if !leave {
            return;
        }
        if !app.stack.is_empty() {
            app.close(f);
        } else if app.behind {
            app.go_behind(f, false);
            self.behind.set(0.0);
        } else {
            // (its keyboard goes with it, as it stood)
            app.search(f, false);
            app.find.keyboard.advance(now + Duration::from_secs(9));
            self.open.set(0.0);
            self.finds.set(0.0);
        }
        self.offs[1] = app.list_ref().shown();
    }

    /// What a finger does. True: it swipes what is in front back, or it is nobody's, and the page has nothing to do with it. It does so from the
    /// glass's left edge at once, and from anywhere else once it goes clearly across, unless what it is on takes it sideways itself.
    #[allow(clippy::too_many_arguments)]
    pub fn touched(&mut self, app: &mut Front, f: &Typography, fonts: &Fonts, glass: &Canvas, kind: u16, x: f32, y: f32, t_us: u64) -> bool {
        match kind {
            TOUCH_DOWN => {
                // (a list that goes somewhere by itself stops)
                (self.glide, self.edge, self.seen) = (None, None, None);
                if let Some(at) = if let Some(Way::Side(slide)) = &mut self.way { slide.catch(x) } else { None } {
                    (self.drawn, self.taken) = (true, 0.0);
                    self.edge = Some(Edge::caught(x, y, t_us, at));
                    return true;
                }
                let may = app.question.is_none() && self.may_go_back(app) && (x < back::edge() || !app.takes_sideways(f, x, y));
                self.edge = may.then(|| Edge::down(x, y, t_us));
                matches!(&self.way, Some(Way::Side(slide)) if pages::early(slide))
            }
            TOUCH_MOVE => {
                if self.edge.as_mut().and_then(|edge| edge.follow(x, y, t_us)).is_none() {
                    return false;
                }
                self.draw_back(app, f, fonts, glass);
                true
            }
            _ => {
                let Some(mut edge) = self.edge.take() else { return false };
                let Some(at) = edge.at else { return false };
                edge.trail.add(t_us, x, y);
                let (leave, speed) = edge.release(at);
                self.let_go(app, f, leave, speed);
                true
            }
        }
    }
    /// A finger has it, and rests.
    pub fn held(&self) -> bool {
        self.drawn && !self.dirty
    }

    // ------------------------------------------------------------ the question

    /// What lies under the box.
    #[cfg(test)]
    pub fn under_it(&self) -> &Canvas {
        &self.b
    }

    /// The box of the whole system over the page (faceplate/ask.rs), which goes on under it: a row that was deleted closes there. `stands`: the page stands in `c`.
    fn question(&mut self, app: &Front, c: &mut Canvas, f: &Typography, fonts: &Fonts, stands: bool) {
        self.have();
        let Some((_, ask)) = &app.question else { return };
        if stands && self.asked.is_none() && app.closes.is_none() {
            // (to draw it anew takes some fifty milliseconds on the phone, and the box came that much later. What was pressed is pressed in this one: `rehearse` draws it again once all of it stands)
            self.b.copy_rows(c, 0, violet::H as i32);
            (self.holds, self.asked, self.pressed) = ([None; 2], Some(app.version), true);
        } else if app.closes.is_some() || self.asked != Some(app.version) {
            self.pressed = false;
            self.under(app, f, fonts, (app.scr(), app.list_ref().shown()), Gone::default());
            self.asked = Some(app.version);
        }
        ask.draw_over(&self.b, c, f);
    }

    // ------------------------------------------------------------ what moves by itself

    /// What moves on the page by itself (its signs, Violet's ring, the caret), drawn again and nothing else; where that was.
    pub fn breathe(&mut self, app: &mut Front, c: &mut Canvas, f: &Typography, fonts: &Fonts) -> Rect {
        if app.scr() == Scr::Full || self.moving(app) {
            return Rect::new(0, 0, 0, 0);
        }
        let page = app.page(f, app.scr());
        let mut parts = pen(app, f, true, |pen| pen.lively(&page, app.list_ref().shown()));
        if let Some((field, text, _)) = app.written() {
            parts.extend(field.lives(text));
        }
        self.parts(app, c, f, fonts, parts)
    }

    /// While nothing moves: the pictures a finger would push to the side, so that it need not wait for them. (Not while the two are
    /// needed for something else: under a question, or for a page that a finger holds.)
    pub fn ready(&mut self, app: &mut Front, f: &Typography) {
        if !app.stack.is_empty() || app.find.open || app.question.is_some() || self.way.is_some() || self.moving(app) {
            return;
        }
        let app = &*app;
        let strip = if app.behind { &app.phone } else { &app.shop };
        let here = strip.goal();
        let beside = if here + 1 < strip.lists.len() { here + 1 } else { here - 1 };
        for n in [here, beside] {
            self.sheet(app, f, n % 2, side_by_side(app.behind, n));
        }
    }

    pub fn glide(&mut self, app: &Front, to: f32) {
        self.glide = Some((app.list_ref().offset(), to, violet::frame::time()));
    }
    /// A page is on its way.
    pub fn on_its_way(&self) -> bool {
        self.way.is_some()
    }
    /// What a swipe goes between, and what is drawn ahead for one.
    #[cfg(test)]
    pub fn pictures(&mut self) -> [&mut Canvas; 3] {
        [&mut self.a, &mut self.b, &mut self.c]
    }
    /// How far the page is that is on its way, and how far down it and the other one are drawn.
    #[cfg(test)]
    pub fn progress(&self) -> Option<(f32, [f32; 2])> {
        self.way.as_ref().map(|w| (match w { Way::Out { p, .. } => p.value, Way::Side(s) => 1.0 - s.x.value / violet::W as f32 }, self.offs))
    }
    /// The page that was on its way is there.
    fn arrive(&mut self) {
        self.way = None;
        self.holds = [None; 2];
        self.dirty = true;
    }
}

/// What stands over the first pages: the store's name, the round keys, the row under them, and the keyboard. None of it moves; behind the phone key the sign of that turns into the way
/// back, and the plus goes. `plus`: that key is among them, and not on its way.
fn over(app: &Front, c: &mut Canvas, f: &Typography, fonts: &Fonts, at: Stands, plus: bool) {
    let ([open, finds, behind, _], keys) = (at, keys_at(app, at));
    p::mid(c, f, p::title(), "App Store", 180.0, p::NAME_Y, INK);
    let pressed = app.press.of(if app.behind { &Hit::Back } else { &Hit::Phone });
    disc(c, [X, p::DISC_Y], pressed, 1.0);
    sign(c, "screen", [X, p::DISC_Y], pressed, 1.0 - ramp(behind, 0.1, 0.5));
    sign(c, "left", [X, p::DISC_Y], pressed, ramp(behind, 0.5, 0.9));
    if plus {
        round_key(c, [PLUS_X, p::DISC_Y], "plus", app.press.of(&Hit::Plus), 1.0 - ramp(behind, 0.0, 0.6));
    }
    if let Some(top) = keys {
        st::foot_edge_between(c, top - between(KEYS_EDGE[0], KEYS_EDGE[1], finds), top, 1.0);
        c.fill(Rect::new(0, page_to(keys), violet::W as i32, violet::H as i32), st::GROUND);
    }
    let head = app.head(open, behind);
    if app.find.open {
        // (its caret comes with the field, not among the words that still stand there)
        app.find.field.awake(app.find.up && open > 0.5);
        app.find.field.around(c, f, &app.find.typed, |c| head.draw(c, f));
    } else {
        head.draw(c, f);
    }
    match keys {
        Some(_) => app.find.keyboard.draw_grey(c, fonts),
        None => fp::home_indicator(c),
    }
}
/// The page goes into the ground over the last bit before the keyboard: the category one still looks at, and what was found, of which one row with its names stands free over the keys. (That is
/// looked through without the keyboard.)
const KEYS_EDGE: [f32; 2] = [26.0, 8.0];
/// The keyboard, if any of it is to be seen: where it begins.
fn keys_at(app: &Front, [open, _, b, _]: Stands) -> Option<f32> {
    (app.find.keyboard.in_view() && b < 1.0 && open > 0.0).then(|| app.find.keyboard.top())
}
/// From this row on nothing of the page is seen (device px).
fn page_to(keys: Option<f32>) -> i32 {
    keys.map_or(violet::H as i32, |top| fp::px(top).clamp(0, violet::H as i32))
}
/// How it stands over a page that lies under another one.
fn stood((_, off, on_): (Scr, f32, [bool; 3])) -> Stands {
    let [open, finds, behind] = on_.map(on);
    [open, finds, behind, off]
}

/// Any page as it stands, with all that lies over it but what is `gone` from it.
#[allow(clippy::too_many_arguments)]
fn whole(app: &Front, c: &mut Canvas, f: &Typography, fonts: &Fonts, (scr, off): (Scr, f32), stands: Stands, gone: Gone) {
    still(app, c, f, fonts, scr, off, false, gone.phone);
    if matches!(scr, Scr::Kind(_) | Scr::Found | Scr::My | Scr::Board) {
        over(app, c, f, fonts, stands, !gone.plus);
    }
}
fn three() -> [Canvas; 3] {
    std::array::from_fn(|_| Canvas::new(violet::W, violet::H))
}

/// The `n`th of the pages side by side: a category, or behind the phone key My apps and the leaderboard.
fn side_by_side(behind: bool, n: usize) -> Scr {
    match (behind, n) {
        (false, _) => Scr::Kind(n as u8),
        (true, 0) => Scr::My,
        (true, _) => Scr::Board,
    }
}

/// A round key, its left top there, `there` of it to be seen: in one grey, whatever passes under it.
fn round_key(c: &mut Canvas, at: [f32; 2], name: &str, pressed: Pressed, there: f32) {
    disc(c, at, pressed, there);
    sign(c, name, at, pressed, there);
}
fn disc(c: &mut Canvas, [x, y]: [f32; 2], pressed: Pressed, there: f32) {
    let (cx, cy, r) = pressed.circle(x + 22.0, y + 22.0, 22.0);
    p::capsule_between(c, cx - r, cx + r, cy - r, 2.0 * r, ground(pressed), there);
}
fn ground(pressed: Pressed) -> violet::Color {
    st::pressed_fill(st::TILE, st::CHOSEN, pressed.tone)
}
/// Where the key with the plus begins, and that key as it stands now: a page comes out of it and goes back into it.
const PLUS_X: f32 = 304.0;
fn plus(app: &Front) -> Origin {
    let pressed = app.press.of(&Hit::Plus);
    let (cx, cy, r) = pressed.circle(PLUS_X + 22.0, p::DISC_Y + 22.0, 22.0);
    Origin { at: [cx - r, cy - r, 2.0 * r, 2.0 * r], corner: r, fill: ground(pressed) }
}
fn sign(c: &mut Canvas, name: &str, [x, y]: [f32; 2], pressed: Pressed, there: f32) {
    if let Some(ink) = p::faint(INK, there) {
        let (cx, cy, _) = pressed.circle(x + 22.0, y + 22.0, 22.0);
        let side = (20.0 * pressed.scale(44.0, 44.0) * 4.0).round() / 4.0;
        p::icon_about(c, name, [cx, cy], side, 1.6, ink);
    }
}

/// One of the first pages as it stands, and nothing that lies over it.
fn leaf(app: &Front, c: &mut Canvas, f: &Typography, scr: Scr, front: bool) {
    let page = app.page(f, scr);
    pen(app, f, front, |pen| pen.page(c, &page, app.down_of(scr), Hit::Back, (&[], 0.0)));
}

/// Any page as it stands. `gone`: the application whose phone is on its way and not on it.
#[allow(clippy::too_many_arguments)]
pub(super) fn still(app: &Front, c: &mut Canvas, f: &Typography, fonts: &Fonts, scr: Scr, off: f32, front: bool, gone: Option<&str>) {
    if scr == Scr::Full {
        // the picture is the page; while it is on its way there is only the dark it comes into
        c.fill(c.bounds(), violet::dusk::own(0));
        if let Some(app_) = app.shown().filter(|_| gone.is_none()) {
            phone(app, c, &app_.key, [0.0, 0.0, 360.0], 0.0);
            round_key(c, [X, p::DISC_Y], "x", if front { app.press.of(&Hit::Back) } else { Pressed::default() }, 1.0);
        }
        return;
    }
    let mut page = app.page(f, scr);
    if let Some(key) = gone {
        without(&mut page, key);
    }
    written(app, c, f, front, |c| pen(app, f, front, |pen| pen.page(c, &page, off, Hit::Back, (&[], 0.0))));
    match scr {
        Scr::Address => app.link_keys.draw_grey(c, fonts),
        Scr::Kind(_) | Scr::Found | Scr::My | Scr::Board => {}
        _ => fp::home_indicator(c),
    }
}

/// A page on which an address is typed, and over it what is taken of that.
fn written(app: &Front, c: &mut Canvas, f: &Typography, front: bool, draw: impl FnOnce(&mut Canvas)) {
    match app.written().filter(|_| front && app.scr() == Scr::Address) {
        Some((field, text, _)) => field.around(c, f, text, draw),
        None => draw(c),
    }
}

/// The page without the phone of application `key`: its name and its maker stay.
fn without(page: &mut Page, key: &str) {
    page.gone = Some(key.to_string());
    // (its key comes late, when the one of the page under it has gone: `between`)
    page.back = false;
}

/// The phone of application `key`, anywhere and in any size, its picture so far out of focus.
fn phone(app: &Front, c: &mut Canvas, key: &str, [x, y, w]: [f32; 3], blur: f32) {
    let pic = app.pics.get(key);
    pics::flying(c, pic, x, y, w, blur);
    if let Some(sign) = app.none.contains(key).then(|| app.apps.iter().find(|a| a.key == key)).flatten().filter(|_| pic.is_none()) {
        let side = 52.0 * (w / 150.0).min(1.0);
        p::sign_out_of_focus(c, &app.marked(sign), x + (w - side) / 2.0, y + (pics::tall(w) - side) / 2.0, side, blur, f64::MAX, p::MARK);
    }
}

/// The pen a page is drawn with, handed to `then`.
fn pen<R>(app: &Front, f: &Typography, front: bool, then: impl FnOnce(&Pen<Hit, Own>) -> R) -> R {
    // (where one types an address there is a caret and no sign)
    let from = if app.scr() == Scr::Address { app.caret } else { app.since };
    // (the picture of a page that is to move is kept: its signs have drawn themselves by then)
    let t = if app.still { 0.0 } else { from.elapsed().as_secs_f64().max(if front { 0.0 } else { SIGNS.as_secs_f64() }) };
    then(&Pen {
        f,
        pics: &app.pics,
        t,
        still: app.still,
        lit: if front && !app.still { app.now.saturating_duration_since(from).as_secs_f64() } else { 0.0 },
        tone: &|h: Hit| if front { app.fading.tone(h) } else { 0.0 },
        pressed: &|h: Hit| if front { app.press.of(&h) } else { Pressed::default() },
        star: app.stars.look(),
        ask: "Search",
        face: &|cv: &mut Canvas, name: &str, x, y| app.faces.draw(cv, name, x, y),
        own: &|cv: &mut Canvas, what: &Own, at: [f32; 4], down, pressed| own(app, cv, f, what, at, (down, pressed), t),
        moves: &|_| false,
    })
}

/// What only this store draws.
fn own(app: &Front, cv: &mut Canvas, f: &Typography, what: &Own, [x, y, w, h]: [f32; 4], (down, pressed): (f32, Pressed), t: f64) {
    let tile = |cv: &mut Canvas, fill| st::tile(cv, x, y, w, h, st::pressed_fill(fill, st::PRESSED, down));
    let mid = y + h / 2.0;
    match what {
        Own::Face(name) => app.faces.draw_big(cv, name, x, y),
        Own::Board(i, you) => {
            let Some(who) = app.people.get(*i) else { return };
            tile(cv, if *you { st::CHOSEN } else { st::TILE });
            f.label(cv, p::thin(34.0, 34.0), &(i + 1).to_string(), p::IN, y + 26.0, INK);
            let name = if *you { format!("@{} · you", who.name) } else { format!("@{}", who.name) };
            p::words(cv, f, &name, 94.0, y + 18.0, 177.0, INK);
            f.label(cv, p::thin(24.0, 30.0), &format!("{} pt", crate::front::count(who.points as u64)), 94.0, y + 38.0, INK);
            // (as far from the row's end as from its edges over and under it)
            app.faces.draw(cv, &who.name, x + w - 21.0 - p::FACE, y + 21.0);
        }
        Own::Mine(it) => {
            tile(cv, st::TILE);
            // (as in the rows of what is installed; it stands still)
            p::sign(cv, &it.sign, x + st::IN, mid - 17.0, p::ROW_SIGN, t, true, p::MARK);
            let (left, mut right) = (x + p::BY_SIGN, x + w - st::IN - it.end);
            if !it.got.is_empty() {
                // (how often it was fetched: the figure, then the sign of that)
                p::icon(cv, "get", right - 16.0, mid - 8.0, 16.0, 1.6, SOFT_TILE);
                f.label_end(cv, p::body(), &it.got, right - 20.0, mid - 10.0, SOFT_TILE);
                right -= 20.0 + f.width(p::body(), &it.got) + 12.0;
            }
            p::words(cv, f, &it.name, left, mid - 20.0, right - left, INK);
            p::words(cv, f, &it.line, left, mid, right - left, SOFT_TILE);
        }
        Own::Signed { sign, name, end } => {
            tile(cv, st::TILE);
            // (where the sign of every row stands, and as large; it stands still: nobody came to look at the signs)
            p::sign(cv, sign, x + st::IN, mid - p::ROW_SIGN / 2.0, p::ROW_SIGN, t, true, p::MARK);
            let left = x + p::BY_SIGN;
            p::words(cv, f, name, left, mid - 10.0, x + w - st::IN - left - end, INK);
        }
        Own::Pill(word) => {
            p::pill(cv, f, x + w - p::end_of(h), mid - 20.0, word, pressed);
        }
        Own::Gone(share) => p::pale(cv, st::rect(x, y, w, h), st::ROW_RADIUS, *share),
        Own::Pale(share) => p::pale(cv, st::rect(x, y, w, h), 0.0, *share),
    }
}

/// Runs the App Store's pages until the phone gets another look (true) or the application ends (false).
#[allow(clippy::too_many_lines)]
pub fn run(scr: &mut Screen, events: &violet::Events, f: &Typography, fonts: &Fonts, store: &mut Store) -> bool {
    // (from here on nothing that has to be asked for or read is waited for)
    store.apart = true;
    let mut app = Front::new(store);
    violet::frame::start_mark("pages");
    app.seen(f);
    violet::frame::start_mark("seen");
    let mut c = scr.canvas();
    let mut show = Show::new();
    show.settle(&mut app);
    let (mut active, mut on_keys, mut warm) = (true, false, false);
    let mut breath = Instant::now();
    #[cfg(target_os = "macos")]
    scene(&mut app, &mut show, f);
    println!("store: ready");
    let mut began = Instant::now();
    // the next frame was said to be due as the loop went to sleep (`due` says "now" once for each)
    let mut said = false;
    loop {
        let (front, pages) = (app.scr(), app.stack.len());
        if meter::part("poll", || app.poll(f)) {
            show.dirty = true;
            // (it came, or it is gone from the phone)
            if active && app.scr() != front {
                show.turned(&mut app, &c, f, fonts, pages);
            }
        }
        // (what lies under the page in front is drawn ahead, a part a turn, while nothing moves)
        let (mut wait, mut more) = (None, false);
        let said_so = std::mem::take(&mut said);
        if active {
            show.after(&mut app, f, fonts);
            meter::part("pictures", || app.pictures(f));
            if app.typing() {
                let (keys, redraw) = app.keyboard().tick();
                show.dirty |= redraw || !keys.is_empty();
                for k in keys {
                    app.key(f, k);
                }
            }
            if let Some((field, text, keys)) = app.written() {
                show.touched |= field.step(text, keys);
                if field.took() {
                    app.cancel_touch();
                }
            }
            if show.dirty || show.moving(&app) {
                // (on the panel's grid, however many touches came since the last frame)
                let due = if said_so { Duration::ZERO } else { violet::frame::due() };
                if !due.is_zero() {
                    wait = Some(due);
                } else if let Some(part) = meter::part("frame", || show.frame(&mut app, &mut c, f, fonts, violet::frame::time())) {
                    meter::part("show", || scr.show(&c, part));
                    breath = Instant::now() + again(&app);
                } else {
                    wait = Some(Duration::from_millis(8));
                }
            } else if Instant::now() >= breath && !show.on_its_way() && app.question.is_none() {
                let part = meter::part("signs", || show.breathe(&mut app, &mut c, f, fonts));
                if !part.is_empty() {
                    violet::frame::paced();
                    scr.show(&c, part);
                }
                breath = Instant::now() + again(&app);
                // (its letters are read from their files once: not in the frame in which it comes up)
                if !std::mem::replace(&mut warm, true) {
                    app.find.keyboard.draw_grey(&mut Canvas::new(violet::W, violet::H), fonts);
                }
                if !meter::part("rehearsal", || show.rehearse(&app, f, fonts)) {
                    meter::part("ready", || show.ready(&mut app, f));
                }
            } else {
                more = meter::part("ahead", || show.ahead(&mut app, f, fonts));
            }
        }
        let busy = app.store.refreshing || !app.store.downloading.is_empty() || app.store.sheet_busy;
        let timeout = if let Some(wait) = wait {
            wait
        } else if !active {
            Duration::from_millis(if busy { 500 } else { 2000 })
        } else if show.held() {
            Duration::from_millis(400)
        } else if show.moving(&app) {
            let due = violet::frame::due();
            said = due.is_zero();
            due
        } else if more {
            Duration::ZERO
        } else {
            let wait = if app.still && !app.typing() { Duration::from_millis(400) } else { breath.saturating_duration_since(Instant::now()) };
            let keys = if app.typing() { app.keyboard().next_tick() } else { None };
            let field = app.written().and_then(|w| w.0.due());
            keys.map(|k| k.saturating_duration_since(Instant::now())).into_iter().chain(field).fold(wait, Duration::min)
        };
        meter::turn("store", began);
        let mut next = match events.recv_timeout(timeout) {
            Ok(e) => Some(e),
            Err(RecvTimeoutError::Timeout) => None,
            Err(_) => return false,
        };
        began = Instant::now();
        while let Some(e) = next {
            next = events.try_recv().ok();
            if e.kind == device::LIFECYCLE && e.value == device::FOCUS_LOST {
                active = false;
                app.store.leave();
                if let Some((field, ..)) = app.written() {
                    field.cancel();
                }
                app.cancel_touch();
                app.keyboard().cancel();
                show.settle(&mut app);
                continue;
            }
            if e.focus_gained() {
                active = true;
                fp::refresh();
                if !crate::studio_on() {
                    return true;
                }
                app.seen(f);
                show.settle(&mut app);
                continue;
            }
            if !active {
                continue;
            }
            if e.kind == device::LIFECYCLE && e.value == device::APPS_CHANGED {
                // (what is there now is on its way: `poll` hears of it)
                app.store.enter();
                continue;
            }
            if !matches!(e.kind, TOUCH_DOWN | TOUCH_MOVE | TOUCH_UP) {
                if let Some(key) = keyboard::from_event(&e).filter(|_| app.typing()) {
                    app.key(f, key);
                    show.dirty = true;
                }
                continue;
            }
            let t_us = scroll::stamp(e.t_us, Instant::now());
            let (x, y) = (e.x as f32 / SCALE, e.y as f32 / SCALE);
            if show.touched(&mut app, f, fonts, &c, e.kind, x, y, t_us) {
                on_keys = false;
                continue;
            }
            // a touch that begins on the keyboard is the keyboard's until it lifts
            if on_keys || (e.kind == TOUCH_DOWN && app.typing() && e.y >= keyboard::TOP && !show.on_its_way()) {
                on_keys = e.kind != TOUCH_UP;
                let context = app.typed().to_string();
                for k in app.keyboard().touch(e.kind, e.x, e.y, &context) {
                    app.key(f, k);
                }
                show.dirty = true;
                continue;
            }
            let asked = meter::part("touch", || app.touch(f, e.kind, x, y, t_us));
            if app.quiet { show.touched = true } else { show.dirty = true }
            show.leads(&mut app, f, fonts, asked);
        }
    }
}

/// On the Mac, a page to begin with: STORE_PAGE=app:moonlander, versions:ID, kind:1, my, board, search:dead … (tools/violet_dev.py mac store).
#[cfg(target_os = "macos")]
fn scene(app: &mut Front, show: &mut Show, f: &Typography) {
    let Ok(all) = std::env::var("STORE_PAGE") else { return };
    for s in all.split(',') {
        let (name, what) = s.split_once(':').unwrap_or((s, ""));
        let one = |app: &Front| app.apps.iter().find(|a| a.key == what || a.id == what).map(|a| app.no(a));
        match name {
            "kind" => app.shop.put(what.parse::<usize>().unwrap_or(0).min(crate::shelf::KINDS.len() - 1)),
            "my" | "board" => {
                app.phone.put((name == "board") as usize);
                app.go_behind(f, true);
            }
            "app" => {
                if let Some(n) = one(app) {
                    app.open(f, Scr::App(n), None);
                }
            }
            "versions" => {
                if let Some(n) = one(app) {
                    app.open(f, Scr::App(n), None);
                    app.open(f, Scr::Versions(n), None);
                }
            }
            "add" => app.open(f, Scr::Add, None),
            "address" => app.open(f, Scr::Address, None),
            "search" => {
                app.search(f, true);
                what.chars().for_each(|c| app.key(f, keyboard::Key::Typed(c)));
            }
            _ => {}
        }
    }
    show.settle(app);
}
