//! What stands in the talk, and on a build's own page, while she makes something: her own dots, which put its outline together (violet::faceplate::made), and under them what is done now. (27
//! December, the owner, of the flower that grew here: "no character"; and of the plant one could have instead: "not needed".) It begins once the app is really being made (builds.rs `made`,
//! work.rs `makes_from`); until then she does something, as before every answer: her ring, and what she does.
//!
//! It stands in one place from the first dot to the end, and so does the line under it, whatever that says by then: what is done, what is asked, why there is no app, or that it is there.
//! Then the outline is the app's tile as it is on Home, and in it the app's own sign, which draws itself. On a build's own page it is her large ring that gives the dots.
//!
//! And that line itself: it is the same one wherever she says what she does.
use super::items::{even_rows, LEFT, RING, UNDER, WIDE};
use super::*;
use fp::made::{self, Form, Made, Moves, Stands, Thing, What};

/// How what is being made stands.
pub enum Grows {
    /// It goes on: what is done now.
    Goes(String),
    /// Its Mac is away.
    Waits(String),
    /// It is finished and waits for a yes: what is asked.
    Asks(String),
    /// It ended without an app, and this is why.
    Ends(String),
    /// It is on this phone, and the last of it comes in: its sign (`violet::shop::parts::of_app`), and what is done until then.
    Comes(String, String),
    /// It is on this phone: its sign, and what is said of it. What has none is no app: it is the phone that was put together.
    There(Option<String>, String),
}
/// What it is then, on her black page.
fn thing(sign: &str) -> Thing {
    Thing { fill: BOX, sign: sign.into() }
}
impl Grows {
    /// What is said under it, and whether that is a line that changes with every step.
    fn says(&self) -> (&str, bool) {
        match self {
            Grows::Goes(words) | Grows::Waits(words) | Grows::Comes(_, words) => (words, true),
            Grows::Asks(words) | Grows::Ends(words) | Grows::There(_, words) => (words, false),
        }
    }
    pub fn words(&self) -> &str {
        self.says().0
    }
    /// What it is as far as one sees anything come or go with it: it goes on, it asks, it ended, it is there.
    fn kind(&self) -> u8 {
        match self {
            Grows::Goes(_) | Grows::Waits(_) | Grows::Comes(..) => 0,
            Grows::Asks(_) => 1,
            Grows::Ends(_) => 2,
            Grows::There(..) => 3,
        }
    }
    fn stands(&self) -> Stands {
        match self {
            Grows::Goes(_) => Stands::Goes,
            Grows::Waits(_) | Grows::Asks(_) => Stands::Waits,
            Grows::Ends(_) => Stands::Failed,
            Grows::Comes(..) | Grows::There(..) => Stands::Done,
        }
    }
}

/// In the middle of the talk, a little under what stands over it, and its words under it.
const BED: f32 = 132.;
const BED_IN: f32 = 12.;
const BED_WORDS: f32 = 20.;
const BED_WIDE: f32 = 280.;
/// (s) It makes room for itself in so long; and when it is done the last line goes, and then what is said of the app comes, while the dots go to its sign.
const MAKES_ROOM: f32 = 0.5;
const GOES: f32 = 0.2;
const COMES: f32 = 0.3;
/// Something of it is nearly always on its way. When for once nothing is, that is only believed after a while: whoever draws it would go to and fro between two ways.
const CALMS: Duration = Duration::from_millis(800);

/// Something that is made, by its number, as it is seen.
pub struct Grew {
    id: u64,
    is: Made,
    /// When it was drawn last, and until when it has every picture of the panel.
    seen: Instant,
    flies: Option<Instant>,
    /// It knows the sign it becomes.
    told: bool,
}
impl Grew {
    /// Its number, and how far it is seen to be.
    #[cfg(test)]
    pub fn is(&self) -> (u64, f32) {
        (self.id, self.is.far())
    }
}

/// What stands in the talk of something that is made: its number and how that stands, and how it stood before; since when (None: it stood there as one came), how much room it had
/// before, how much it has, and whether it came where a line of hers was.
#[derive(Clone, Copy)]
pub struct Bloomed {
    id: u64,
    kind: u8,
    was: Option<u8>,
    since: Option<Instant>,
    had: f32,
    has: f32,
    /// The room of the keys that stood under it until then, what is left of that, and that of those that are there now.
    keys_had: f32,
    keys_left: f32,
    keys: f32,
    over_a_line: bool,
}

/// How it stands since when (s). It comes softly where one looks on; what one comes back to stands.
fn since(p: &Pen, id: u64, how: &Grows) -> (Bloomed, f32) {
    let (v, kind) = (p.view, how.kind());
    let mut b = v.bloomed.get().filter(|b| b.id == id);
    if b.is_none_or(|b| b.kind != kind) {
        let over_a_line = v.doing.borrow().is.as_ref().is_some_and(|d| matches!(d.says, Says::Ring | Says::Line));
        let since = (v.settled.get() && !motion::reduced()).then_some(p.now);
        let new = Bloomed { id, kind, was: b.map(|b| b.kind), since, had: b.map_or(if over_a_line { RING + UNDER + said().line } else { 0. }, |b| b.has), has: 0., keys_had: b.map_or(0., |b| b.keys + b.keys_left), keys_left: 0., keys: 0., over_a_line: b.is_none() && over_a_line };
        v.bloomed.set(Some(new));
        b = Some(new);
    }
    let b = b.expect("it was put there");
    (b, b.since.map_or(f32::INFINITY, |at| p.now.saturating_duration_since(at).as_secs_f32()))
}
/// It is still on its way.
pub fn blooming(v: &View) -> bool {
    let all = MAKES_ROOM.max(GOES + COMES);
    v.opened.get() || v.bloomed.get().and_then(|b| b.since).is_some_and(|at| v.drawn.get().is_none_or(|d| d.saturating_duration_since(at).as_secs_f32() < all))
}
/// How far it has made room for itself after `t` seconds, and the page with it: a spring without a swing, so it sets off from rest.
fn makes_room(t: f32) -> f32 {
    let wt = 17. * t;
    if t >= MAKES_ROOM { 1. } else { 1. - (1. + wt) * (-wt).exp() }
}
fn soft(k: f32) -> f32 {
    motion::cubic_bezier(0.25, 0.6, 0.25, 1., k.clamp(0., 1.))
}
/// How much of what stands there now is there: of the words and the keys.
fn come(kind: u8, t: f32) -> f32 {
    soft(match kind {
        0 => 1.,
        3 => (t - GOES) / COMES,
        _ => (t - WORDS_GO) / WORDS_COME,
    })
}

/// How much room it takes in the talk, what is left over it, and of the keys under it how much there is of their room, and of themselves. (Where the page is full, what stands over them
/// goes up for them, and down again when they have been answered.)
pub fn room(p: &Pen, id: u64, how: &Grows, apart: f32) -> (f32, f32, (f32, f32)) {
    let (b, t) = since(p, id, how);
    let lines = match how.says() {
        (_, true) => 1,
        (words, _) => even_rows(p.f, said(), words, BED_WIDE),
    };
    let k = makes_room(t);
    let has = menus::between(b.had, BED_IN + BED + BED_WORDS + said().line * lines as f32, k);
    let keys_left = b.keys_had * (1. - k);
    p.view.bloomed.set(Some(Bloomed { has, keys_left, keys: 0., ..b }));
    (has + keys_left, if b.was.is_some() || b.over_a_line { apart } else { apart * k }, (k, come(b.kind, t)))
}
/// The keys under it take so much room now.
pub fn keyed(v: &View, room: f32) {
    v.bloomed.set(v.bloomed.get().map(|b| Bloomed { keys: room, ..b }));
}

impl View {
    /// What was made for `id` in front of somebody is not all there yet, though its app is: the last of it comes in first.
    pub fn opens_yet(&self, id: u64, now: Instant) -> bool {
        self.settled.get() && !motion::reduced() && self.grown.borrow().iter().any(|g| g.id == id && g.is.form() == Form::Large && !g.is.whole() && now.saturating_duration_since(g.seen) < Duration::from_millis(500))
    }
    /// Something of `id` was put together in front of somebody.
    pub fn saw(&self, id: u64) -> bool {
        self.grown.borrow().iter().any(|g| g.id == id && g.is.form() == Form::Large)
    }
    /// Something of it is on its way.
    pub fn grows(&self, now: Instant) -> bool {
        self.grown.borrow().iter().any(|g| g.flies.is_some_and(|until| now < until) && now.saturating_duration_since(g.seen) < Duration::from_millis(500))
    }
}

/// It in the talk, its top at `y`.
pub fn draw(p: &mut Pen, y: f32, id: u64, what: What, share: f32, how: &Grows) {
    let (b, t) = since(p, id, how);
    let (words, there) = (y + BED_IN + BED + BED_WORDS, come(b.kind, t));
    stands(p, id, what, share, how, (180., y + BED_IN + BED / 2.), BED, there);
    match how.says() {
        (what, true) => doing(p, Says::Grows, what, words),
        (text, _) => {
            doing_ends(p);
            p.faded(there, |p| {
                p.balanced(said(), text, (360. - BED_WIDE) / 2., (360. + BED_WIDE) / 2., words, INK);
            });
        }
    }
}

/// On a build's own page: where the middle of it is, how large it is, and how far under that middle its words begin. As it is, with keys under it, and while one writes.
const PAGE: [(f32, f32, f32); 3] = [(292., 268., 182.), (236., 220., 146.), (190., 172., 112.)];

/// It on a build's own page, which begins at `top`; `small`: how far one writes. As long as nothing is made (`share`) it is her ring, which thinks, and that ring is what it is made of
/// then. `steps`: how many there were, or how long all of it took; a touch on that shows them. `here`: her ring is drawn here and not elsewhere.
#[allow(clippy::too_many_arguments)]
pub fn page(p: &mut Pen, top: f32, small: f32, id: u64, what: What, share: Option<f32>, how: &Grows, (steps, did): (&str, &Did), here: bool) {
    let (b, t) = since(p, id, how);
    let keyed = |kind: u8| f32::from(u8::from(kind != 0));
    let k = menus::between(keyed(b.was.unwrap_or(b.kind)), keyed(b.kind), makes_room(t));
    let part = |of: fn(&(f32, f32, f32)) -> f32| {
        let [rest, keys, writes] = PAGE.each_ref().map(of);
        menus::between(menus::between(rest, keys, k), writes, small)
    };
    let (middle, side, under) = (top + part(|a| a.0), part(|a| a.1), part(|a| a.2));
    match share {
        None if here => ring(p, Spot::Work, 180. - side / 2., middle - side / 2., side, fp::ring::Mode::Think, 0.),
        None => {}
        Some(share) => stands(p, id, what, share, how, (180., middle), side, come(b.kind, t)),
    }
    let y = middle + under;
    // (under the words how many steps there were: that goes and comes with them)
    let counts = |p: &mut Pen, steps: &str, y: f32| {
        if steps.is_empty() {
            return;
        }
        let hit = Hit::Steps(did.clone());
        let tone = p.tone(&hit, (LEFT, y, WIDE, 20.));
        let c = violet::mix(SOFT, WHITE, tone) | 0xff00_0000;
        let w = p.width(super::pen::small(), steps);
        let left = (360. - w - 20.) / 2.;
        p.text(super::pen::small(), steps, fp::snap(left), y, c);
        p.sign("right", left + w + 5., y + 2.5, 15., 1.8, c);
        p.hit(hit, left - 20., y - 12., w + 60., 44.);
    };
    match how.says() {
        (what, true) => {
            doing(p, Says::Page, what, y);
            counts(p, steps, y + 32.);
            p.view.doing.borrow_mut().steps = (steps.into(), y + 32.);
        }
        (text, _) => {
            doing_ends(p);
            let (was, stood) = p.view.doing.borrow().steps.clone();
            if t < WORDS_GO {
                p.faded(1. - t / WORDS_GO, |p| counts(p, &was, stood));
            }
            p.faded(come(b.kind, t), |p| {
                let rows = p.balanced(name(), text, (360. - WIDE) / 2., (360. + WIDE) / 2., y, INK);
                if t >= WORDS_GO {
                    counts(p, steps, y + name().line * rows as f32 + 10.);
                }
            });
        }
    }
}
/// How much of the keys under it on its own page is there.
pub fn keys(p: &Pen, id: u64, how: &Grows) -> f32 {
    let (b, t) = since(p, id, how);
    come(b.kind, t)
}

/// What is made, its middle at `mid` and `side` across. `there`: how much of the app's sign is there, where nobody saw it come out of anything.
#[allow(clippy::too_many_arguments)]
fn stands(p: &mut Pen, id: u64, what: What, share: f32, how: &Grows, mid: (f32, f32), side: f32, there: f32) {
    let sign = match how {
        Grows::Comes(sign, _) | Grows::There(Some(sign), _) => Some(sign.as_str()),
        // (a system is there once it is in its place)
        Grows::There(None, _) => Some(""),
        _ => None,
    };
    let far = p.view.grown.borrow().iter().find(|g| g.id == id && g.is.form() == Form::Large).map(|g| g.is.far());
    if let (Grows::There(..), Some(sign), None) = (how, sign, far) {
        // (nobody saw it come out of anything: it gets clear where it stands)
        return made::stands(p.cv, what, (mid.0, mid.1 + p.down), side, &thing(sign), INK, there * p.seen);
    }
    let (share, stands) = match how.stands() {
        Stands::Done => (1., Stands::Done),
        // (what is done comes in while it asks, and then it waits)
        Stands::Waits if matches!(how, Grows::Asks(_)) && far.is_none_or(|far| far < share - 0.01) => (share, Stands::Goes),
        stands => (share, stands),
    };
    made(p, id, what, Form::Large, side, share, stands, mid, sign);
}

/// It a picture further, and drawn. One that begins in front of somebody begins as her ring: on a build's own page as the one that stood there.
#[allow(clippy::too_many_arguments)]
fn made(p: &mut Pen, id: u64, what: What, form: Form, side: f32, share: f32, stands: Stands, mid: (f32, f32), sign: Option<&str>) {
    let v = p.view;
    let looks_on = v.settled.get() && !motion::reduced() && matches!(stands, Stands::Goes | Stands::Waits);
    let anew = || {
        let mut glow = v.glow.borrow_mut();
        if looks_on && form == Form::Large && glow.was.is_some_and(|w| w.0 == Spot::Work) {
            (glow.was, glow.flies, glow.out) = (None, None, None);
            Made::begins_in(&glow.ring, what, side)
        } else if looks_on {
            Made::begins(what, form, side)
        } else {
            // (how it ended is as it is by now)
            let mut is = Made::at(what, form, side, share);
            is.step(share, stands, 99.);
            is
        }
    };
    let mut all = v.grown.borrow_mut();
    let at = all.iter().position(|g| g.id == id && g.is.form() == form).unwrap_or_else(|| {
        if all.len() >= 12 {
            all.remove(0);
        }
        all.push(Grew { id, is: anew(), seen: p.now, flies: None, told: false });
        all.len() - 1
    });
    let g = &mut all[at];
    // (tried again it begins anew)
    let goes = matches!(stands, Stands::Goes | Stands::Waits);
    if goes && (g.is.stands() == Stands::Failed || share < g.is.far() - 0.3 || g.is.what() != what) {
        *g = Grew { is: anew(), flies: None, told: false, ..*g };
    }
    let was = g.is.whole();
    g.is.step(share, stands, p.now.saturating_duration_since(g.seen).as_secs_f32());
    g.seen = p.now;
    if let Some(sign) = sign.filter(|_| !std::mem::replace(&mut g.told, true)) {
        g.is.becomes(thing(sign));
    }
    if stands == Stands::Done && !was && g.is.whole() {
        v.opened.set(true);
    }
    let moves = g.is.moves();
    if moves == Moves::Flies {
        g.flies = Some(p.now + CALMS);
    }
    let ink = p.ink(INK);
    g.is.draw(p.cv, mid.0, mid.1 + p.down, side, ink);
    drop(all);
    if moves != Moves::Still {
        // (what falls apart goes a little further down than anything of it was)
        let half = side / 2. + 6.;
        p.lives(mid.0 - half, mid.1 - half, 2. * half, 2. * half + 6., if v.stirs.get() & GROWS != 0 { 0 } else { moves.every().unwrap_or(40).max(33) });
    }
}
/// The same as a small sign among others, in the box of `side` at (x, y).
pub fn small(p: &mut Pen, id: u64, what: What, (x, y): (f32, f32), side: f32, share: f32, waits: bool) {
    made(p, id, what, Form::Small, side, share, if waits { Stands::Waits } else { Stands::Goes }, (x + side / 2., y + side / 2.), None);
}

// ---------------------------------------------------------------- what she does now

/// Where she says what she does now.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Says {
    /// Under her ring, as before every answer.
    Ring,
    /// Beside her ring, in the line of a build.
    Line,
    /// Under what grows.
    Grows,
    /// Under the large ring of a build's own page.
    Page,
}
#[derive(Clone)]
struct Told {
    words: String,
    says: Says,
    x: f32,
    y: f32,
    w: f32,
}
/// What she does now, in a line of its own. Other words come when those before them are gone, in the same place or in another one: never is one line read over the other.
#[derive(Default)]
pub struct Doing {
    is: Option<Told>,
    was: Option<Told>,
    at: Option<Instant>,
    /// How many steps there were, as it stood under that on a build's own page, and where.
    steps: (String, f32),
    /// It is on the page that is drawn now.
    here: bool,
}
/// (s)
const WORDS_GO: f32 = 0.11;
const WORDS_COME: f32 = 0.22;

impl Doing {
    pub fn changes(&self, now: Instant) -> bool {
        self.at.is_some_and(|at| now.saturating_duration_since(at).as_secs_f32() < WORDS_GO + WORDS_COME)
    }
    pub fn begin(&mut self) {
        self.here = false;
    }
    /// A page without it is drawn: there it begins anew.
    pub fn end(&mut self) {
        if !self.here {
            *self = Doing::default();
        }
    }
    #[cfg(test)]
    pub fn says(&self) -> Option<(Says, &str)> {
        self.is.as_ref().map(|d| (d.says, d.words.as_str()))
    }
}

/// The line, its top at `y`: at the left under her ring, else in the middle.
pub fn doing(p: &mut Pen, says: Says, words: &str, y: f32) {
    says_so(p, says, words, None, y, WIDE);
}
/// The same beside her ring, its left at `x`, and no wider than `wide`.
pub fn doing_in(p: &mut Pen, words: &str, x: f32, y: f32, wide: f32) {
    says_so(p, Says::Line, words, Some(x), y, wide);
}
fn says_so(p: &mut Pen, says: Says, words: &str, x: Option<f32>, y: f32, wide: f32) {
    let style = if says == Says::Page { name() } else { said() };
    let words = p.f.fit(style, words, wide);
    let w = p.width(style, &words);
    let is = Told { x: x.unwrap_or(if says == Says::Ring { LEFT } else { fp::snap((360. - w) / 2.) }), y: y + p.down, words, says, w };
    let stands = !p.view.settled.get() || motion::reduced();
    let (was, t) = {
        let mut d = p.view.doing.borrow_mut();
        d.here = true;
        if d.is.as_ref().is_none_or(|d| d.says != says || d.words != is.words) {
            d.was = d.is.take().filter(|_| !stands);
            d.at = (!stands).then_some(p.now);
        }
        d.is = Some(is.clone());
        if !d.changes(p.now) {
            (d.at, d.was) = (None, None);
        }
        (d.was.clone(), d.at.map_or(f32::INFINITY, |at| p.now.saturating_duration_since(at).as_secs_f32()))
    };
    match &was {
        Some(was) if t < WORDS_GO => told(p, was, 1. - t / WORDS_GO),
        _ => told(p, &is, soft((t - if was.is_some() { WORDS_GO } else { 0. }) / WORDS_COME)),
    }
    // (until the new ones are there both places are drawn, in every picture)
    if t.is_finite() {
        for d in [Some(&is), was.as_ref()].into_iter().flatten() {
            p.lives(d.x, d.y - p.down, WIDE.min(360. - d.x), style.line, 0);
        }
    }
}
/// Nothing is done any more, or it is said in another way: what stood there last goes.
pub fn doing_ends(p: &mut Pen) {
    let mut d = p.view.doing.borrow_mut();
    if let Some(is) = d.is.take() {
        (d.was, d.at) = (Some(is), Some(p.now));
    }
    d.here = true;
    let (was, at) = (d.was.clone(), d.at);
    drop(d);
    if let (Some(was), Some(at)) = (was, at) {
        let t = p.now.saturating_duration_since(at).as_secs_f32();
        if t < WORDS_GO && p.view.settled.get() && !motion::reduced() {
            told(p, &was, 1. - t / WORDS_GO);
        }
    }
}
fn told(p: &mut Pen, d: &Told, there: f32) {
    let y = d.y - p.down;
    p.faded(there, |p| match d.says {
        Says::Page => p.text(name(), &d.words, d.x, y, INK),
        _ => p.shimmer(said(), &d.words, d.x, y, d.w + 1.),
    });
}

#[cfg(test)]
mod tests;
