//! My Violet as a whole: which pages are open one over the other, what is known now, and what a finger does. Nothing here draws (draw.rs)
//! and nothing waits: what takes time runs beside it.
use crate::draw::{Life, Moves, Pen, Typed};
use crate::facts::{encode, Facts, Sources, Way, WANTS};
use crate::kit;
use crate::looks::Look;
use crate::pages::{self, Hit, Page, Scr, KEY};
use std::cell::RefCell;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use violet::{
    device::{TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP},
    faceplate::{
        self as fp,
        ask::{self, Ask as Box_, Row, Said},
        scroll::Scroller,
        spring::{spring, Motion},
        tokens::{gesture, Spring},
        touch::Touch,
        Typography,
    },
    keyboard::{self, Key, Keyboard},
    phone,
    select::Field,
    shop::{parts as p, pics, versions::Opens},
};

/// A row that was deleted closes.
const CLOSES: Spring = spring(0.34, 1.0);
/// The finger is off a key when it is so far from it.
const OFF: f32 = 24.0;
/// A page of an app waits this long for how much that keeps.
const WEIGHS: Duration = Duration::from_millis(40);
/// A name is at most this long.
const NAME_MAX: usize = 24;
/// The file the App Store leaves for My Violet: whose page to show.
const ASKED: &str = "/tmp/.faceplate-mine";

/// A page that is open.
pub struct Open {
    pub scr: Scr,
    pub page: Page,
    pub list: Scroller,
    /// Since when it is to be seen.
    pub came: Instant,
}

/// A name while it is typed in its row.
pub struct Typing {
    hit: Hit,
    pub text: String,
    /// The caret, and what is taken of the name: all of it at first.
    pub field: Field,
    pub keys: Keyboard,
    /// Where the page stands without the keys, and where so that the row is over them.
    way: (f32, f32),
    /// The touch that is down began on the keyboard; or beside it, where it (`Some`) ends the typing or swipes the page back.
    on_keys: bool,
    beside: Option<(f32, f32)>,
    /// It is kept, and the keys go down.
    pub done: bool,
}

/// The box about an app: the rest of what one does with it, or whether it is to be deleted, or what it keeps.
pub struct Question {
    pub ask: Box_,
    about: About,
    id: String,
    title: String,
    hear: Option<mpsc::Receiver<String>>,
    /// What each row of the rest is.
    rows: Vec<Rest>,
    /// What is done once the box is away: the page moves then, and lies still under it before.
    then: Option<Hit>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum About {
    Rest,
    Delete,
    Clear,
}
/// What one does with an app more rarely than to open it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rest {
    Rename,
    OnHome,
    Permissions,
    Store,
    /// What it keeps goes, or all of it: the box becomes the question.
    Clear,
    Delete,
}

struct Down {
    at: (f32, f32),
    hit: Option<Hit>,
    in_list: bool,
    /// The page goes with the finger from here on.
    scrolls: bool,
}

/// A place on the page that an application comes out of, and goes back into when it is left (points): its screen there, how round that is, and how
/// wide what stands round it is and goes with it, a phone's body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub at: [f32; 4],
    pub corner: f32,
    pub edge: f32,
}

/// What the loop has to show after a touch.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    Open(Scr),
    Back,
}

pub struct Hub {
    pub src: Sources,
    pub facts: Facts,
    pub open: Vec<Open>,
    pub touch: Touch<Hit>,
    /// What of it moved in the last step.
    pub keys: Vec<Hit>,
    pub life: RefCell<Life>,
    /// The app whose page is open, or that a finger is on: how it looks. And which row of the page of its versions is open.
    pub look: Look,
    pub opens: Opens,
    /// How much an app keeps is asked for beside what is drawn as soon as a finger comes down on what leads to its page: whose, and the answer.
    weighs: Option<(String, mpsc::Receiver<String>)>,
    /// What the pages are measured with. (Its letters are those everything is drawn with: they are read once.)
    f: Typography,
    down: Option<Down>,
    pub typing: Option<Typing>,
    pub question: Option<Question>,
    /// The app deleted last: its id and its name, as long as somebody may want it back.
    gone: Option<(String, String)>,
    /// A row closes: from which height on, and how much of it is still open.
    pub gap: Option<(f32, Motion)>,
    /// The App Store led here: Back goes there again.
    from_store: bool,
    /// The page in front has done what it was for.
    leaves: bool,
    looked: Instant,
    /// How often the pages were laid out: a picture of one is as of then.
    pub laid: u32,
    /// The phone, a file that is left for another application, and a wish for Violet.
    pub sys: fn(&str) -> String,
    pub leave: fn(&str, &str),
    pub ask: fn(&str),
    /// Another application opens; or it comes out of this place on the page, and back there when it is left.
    pub go: fn(&str),
    pub out: fn(&str, Spot),
    /// One that is to come out of its place, as soon as that is on the glass as it is at rest (`leads_out`), and what is drawn again for it: the
    /// window begins as the picture of what stands there.
    outward: Option<(String, Spot)>,
    anew: Vec<Hit>,
}

impl Hub {
    pub fn new(src: Sources, now: Instant) -> Hub {
        let facts = Facts::of(&src);
        let mut h = Hub {
            src,
            facts,
            open: vec![Open { scr: Scr::First, page: Page::default(), list: Scroller::new(800.0, 0.0), came: now }],
            touch: Touch::default(),
            keys: Vec::new(),
            life: RefCell::new(Life::new()),
            look: Look::default(),
            opens: Opens::default(),
            weighs: None,
            f: Typography::load(),
            down: None,
            typing: None,
            question: None,
            gone: None,
            gap: None,
            from_store: false,
            leaves: false,
            looked: now,
            laid: 0,
            sys: violet::sys,
            leave: |path, text| {
                if let Err(e) = std::fs::write(path, text) {
                    println!("myviolet: {path}: {e}");
                }
            },
            ask: |wish| {
                if let Err(e) = fp::ask_agent(wish) {
                    println!("myviolet: Violet is not asked: {e}");
                }
            },
            go: |app| {
                if let Err(e) = fp::request_open(app) {
                    println!("myviolet: {app} does not open: {e}");
                }
            },
            out: |app, Spot { at, corner, edge }| {
                // (runtime/open/places.rs: what came from a place goes back to that place. A system that does not know it yet
                // opens it by way of Home)
                let px = |v: f32| (v * fp::SCALE).round() as i32;
                let [x, y, w, h] = at.map(px);
                let said = violet::sys(&format!("open-here {app} {x} {y} {w} {h} {} {}", (corner * fp::SCALE) as i32, px(edge)));
                if said.trim() != "ok" {
                    println!("myviolet: {app} does not come out of its place: {}", said.trim());
                    if let Err(e) = fp::request_open(app) {
                        println!("myviolet: {app} does not open: {e}");
                    }
                }
            },
            outward: None,
            anew: Vec::new(),
        };
        h.lay(now);
        h
    }

    pub fn top(&self) -> &Open {
        self.open.last().expect("the first page is always open")
    }
    fn top_mut(&mut self) -> &mut Open {
        self.open.last_mut().expect("the first page is always open")
    }

    fn page_of(&self, scr: &Scr) -> Page {
        match scr {
            Scr::First => pages::first(&self.facts),
            Scr::Apps(_) => pages::apps(&self.facts),
            Scr::App(id) => {
                let typed = self.typing.as_ref().is_some_and(|t| !t.done && matches!(t.hit, Hit::Name(_)));
                pages::app(&self.f, &self.facts, id, pages::here(&self.facts, id).is_some_and(|word| self.look.has(id, &word)), typed)
            }
            Scr::Versions(id) => pages::versions_of(&self.f, &self.facts, id, &self.opens),
            Scr::Mac => pages::mac(&self.facts),
            Scr::Phone => pages::naming(&self.facts),
            Scr::Battery => pages::battery(&self.facts),
            Scr::Storage => pages::storage(&self.facts),
        }
    }
    /// The page in front has come: its signs move.
    pub fn came(&mut self, now: Instant) {
        self.top_mut().came = now;
    }
    /// Every open page as the facts have it now.
    pub fn lay(&mut self, now: Instant) {
        self.laid = self.laid.wrapping_add(1);
        let front = self.open.len() - 1;
        for n in 0..=front {
            let page = self.page_of(&self.open[n].scr);
            // (what is left of the glass over the keys)
            let view = self.typing.as_ref().filter(|_| n == front).map_or(800.0, |t| t.keys.top().min(800.0));
            self.open[n].list.resize(view, (page.height - view).max(0.0));
            self.open[n].page = page;
        }
        self.life.borrow_mut().says(&self.facts, now);
    }
    /// The word of the picture on the page of an app: of the version that is here.
    fn looks(&self, id: &str) -> Vec<String> {
        pages::here(&self.facts, id).into_iter().collect()
    }
    /// A page about an app is there from now on: what it looks like is read, and how much it keeps.
    fn takes(&mut self, scr: &Scr) {
        let Some(id) = scr.app() else { return };
        let looks = self.looks(id);
        if !looks.is_empty() {
            self.look.take(id, &looks);
        }
        if matches!(scr, Scr::App(_)) {
            self.weigh(id);
            // (what is not known in time comes into its row later: that stands far down)
            self.weighed(WEIGHS, None);
        }
    }
    /// How much an app keeps is asked for.
    fn weigh(&mut self, id: &str) {
        if self.weighs.as_ref().is_some_and(|w| w.0 == id) {
            return;
        }
        let (tell, hear) = mpsc::channel();
        let (sys, line) = (self.sys, format!("storage {id}"));
        std::thread::spawn(move || tell.send(sys(&line)));
        self.weighs = Some((id.into(), hear));
    }
    /// The answer to that, waited for so long. True: it is known now, and was not. (Laid out anew at `now`, if there is a page for it.)
    fn weighed(&mut self, wait: Duration, now: Option<Instant>) -> bool {
        let Some(answer) = self.weighs.as_ref().and_then(|w| w.1.recv_timeout(wait).ok()) else { return false };
        let Some((id, _)) = self.weighs.take() else { return false };
        let Some(bytes) = answer.trim().strip_prefix("keeps=").and_then(|n| n.parse().ok()) else { return false };
        self.src.keeps.insert(id.clone(), bytes);
        self.facts.keeps_now(&id, bytes);
        if let Some(now) = now {
            self.lay(now);
        }
        true
    }

    // ------------------------------------------------------------ what is known

    /// Everything is read anew: My Violet is seen again, or something was done.
    pub fn read(&mut self, now: Instant) {
        self.src = Sources { looks: self.look.list(), keeps: std::mem::take(&mut self.src.keeps), ..Sources::read() };
        self.learn(now);
        self.look.only(&self.facts.installed);
        // (pictures from before versions were told apart are given to the one that was here then)
        self.look.adopt(|id, at| self.facts.was(id, at));
        let looks = self.look.list();
        if looks != self.src.looks {
            self.src.looks = looks;
            self.learn(now);
        }
        // (there may be another version of the app by now whose page is open)
        if let Some(scr) = self.open.iter().rev().find(|o| o.scr.app().is_some()).map(|o| o.scr.clone()) {
            self.takes(&scr);
            self.lay(now);
        }
    }
    /// Somebody comes back from the app whose page is open: it stands on its phone as they left it. True: it looked otherwise until now.
    pub fn comes_back(&mut self, now: Instant) -> bool {
        let Scr::App(id) = self.top().scr.clone() else { return false };
        let Some(here) = self.looks(&id).into_iter().next() else { return false };
        let new = self.look.seen(&id, &here);
        if new {
            // (where its sign was there is a picture now)
            self.lay(now);
        }
        new
    }
    pub fn learn(&mut self, now: Instant) {
        self.facts = Facts::of(&self.src);
        // (an app that is gone has no page)
        let facts = &self.facts;
        if self.question.is_none() {
            self.open.retain(|o| o.scr.app().is_none_or(|id| facts.installed.contains(id)));
        }
        self.looked = now;
        self.lay(now);
    }
    /// Once a second, while nothing moves: what Violet does, the charge. True when something is another than it was.
    pub fn look(&mut self, now: Instant) -> bool {
        if now.saturating_duration_since(self.looked) < Duration::from_secs(1) {
            return false;
        }
        self.looked = now;
        let src = std::mem::take(&mut self.src).now();
        let new = Facts::of(&src) != self.facts;
        self.src = src;
        if new {
            self.learn(now);
        }
        new
    }
    /// The App Store left word whose page to show.
    pub fn asked(&mut self, now: Instant) {
        let Ok(id) = std::fs::read_to_string(ASKED) else { return };
        let _ = std::fs::remove_file(ASKED);
        self.lead(id.trim(), now);
    }
    fn lead(&mut self, id: &str, now: Instant) {
        if self.facts.installed.contains(id) {
            self.typed(now);
            self.typing = None;
            self.open.truncate(1);
            self.push(Scr::App(id.into()), now);
            self.from_store = true;
        }
    }

    // ------------------------------------------------------------ the pages

    pub fn push(&mut self, scr: Scr, now: Instant) {
        self.touch.rest();
        self.down = None;
        self.takes(&scr);
        if matches!(scr, Scr::Versions(_)) {
            self.opens = Opens::default();
        }
        let page = self.page_of(&scr);
        let mut list = Scroller::new(800.0, page.max());
        match &scr {
            Scr::Apps(group) => list.set(pages::apps_at(&page, *group)),
            Scr::Battery => self.life.borrow_mut().fresh_level(now),
            _ => {}
        }
        self.life.borrow_mut().anew();
        let names = scr == Scr::Phone;
        self.open.push(Open { scr, page, list, came: now });
        self.life.borrow_mut().says(&self.facts, now);
        if names {
            self.type_in(Hit::PhoneName, true, now);
        }
    }
    /// The page in front is gone.
    pub fn pop(&mut self, now: Instant) {
        self.typed(now);
        self.typing = None;
        self.touch.rest();
        self.down = None;
        if self.open.len() > 1 {
            self.open.pop();
        }
        self.from_store &= self.open.len() > 1;
        self.life.borrow_mut().anew();
        self.lay(now);
    }

    // ------------------------------------------------------------ a name

    /// The name in the row `hit` is typed from now on, all of it taken. `stands`: the keys come with the page.
    fn type_in(&mut self, hit: Hit, stands: bool, now: Instant) {
        let text = match &hit {
            Hit::PhoneName => self.facts.name.clone(),
            Hit::Name(id) => self.facts.title(id),
            _ => return,
        };
        let mut keys = Keyboard::with_action("done").leading();
        let field = Field::new(NAME_MAX);
        if !text.is_empty() { field.all() }
        if stands { keys.stand() } else { keys.show() }
        let off = self.top().list.offset();
        let foot = self.top().page.find(&hit).map_or(0.0, |q| q.at[1] + q.at[3]);
        // (the name of an app is typed at the head of its page, where it stands)
        let to = if matches!(hit, Hit::Name(_)) { 0.0 } else { (foot + 16.0 - keyboard::TOP as f32 / fp::SCALE).max(off).max(0.0) };
        self.typing = Some(Typing { field, text, hit, keys, way: (off, to), on_keys: false, beside: None, done: false });
        self.lay(now);
        fp::feel::haptic("tick");
    }
    /// The name is as it was typed, and the keys go down.
    fn typed(&mut self, now: Instant) {
        let Some(t) = self.typing.as_mut().filter(|t| !t.done) else { return };
        t.keys.hide();
        t.done = true;
        let (off, max) = self.open.last().map_or((0.0, 0.0), |o| (o.list.offset(), o.page.max()));
        t.way = (off.min(max), off);
        let (hit, name) = (t.hit.clone(), t.text.trim().to_string());
        let word = |name: &str| if name.is_empty() { "-".into() } else { encode(name) };
        match &hit {
            Hit::PhoneName => {
                self.src.name = word(&name);
                (self.sys)(&format!("set fp.phoneName {}", self.src.name));
            }
            Hit::Name(id) => {
                // (its own name is none somebody gave it)
                let word = word(if name == self.facts.own_title(id) { "" } else { &name });
                (self.sys)(&format!("set fp.names.{id} {word}"));
                let key = format!("fp.names.{id}=");
                let mut names: String = self.src.names.lines().filter(|l| !l.starts_with(&key)).map(|l| format!("{l}\n")).collect();
                names += &format!("{key}{word}\n");
                self.src.names = names;
            }
            _ => {}
        }
        // (it has been read in its row already as it was typed)
        self.life.borrow_mut().anew();
        self.learn(now);
    }
    /// Keys, from the glass or a real keyboard.
    pub fn write(&mut self, pressed: Vec<Key>, now: Instant) {
        let mut done = false;
        if let Some(t) = self.typing.as_mut().filter(|t| !t.done) {
            for key in pressed {
                if t.keys.emoji_search_input(key) {
                    continue;
                }
                match key {
                    Key::Go => done = true,
                    key => {
                        t.field.press(&mut t.keys, key, &mut t.text, NAME_MAX);
                    }
                }
            }
        }
        if done {
            // (a page that is there for the name alone goes, and its keys with it)
            if self.top().scr == Scr::Phone { self.leaves = true } else { self.typed(now) }
        }
    }
    /// What is taken of the name moves. True: it is to be drawn again.
    pub fn name_moves(&mut self) -> bool {
        let Some(t) = self.typing.as_mut().filter(|t| !t.done) else { return false };
        let moves = t.field.step(&t.text, &t.keys);
        if t.field.took() {
            t.beside = None;
        }
        moves
    }
    pub fn is_typing(&self) -> bool {
        self.typing.as_ref().is_some_and(|t| !t.done)
    }

    // ------------------------------------------------------------ a finger

    /// What a finger at (x, y) is on, and whether that scrolls: what floats does not take the page along.
    fn hit(&self, x: f32, y: f32) -> Option<(Hit, bool)> {
        let o = self.top();
        let near = |at: [f32; 4]| (x - at[0] - 22.0).hypot(y - at[1] - 22.0) < 28.0;
        if self.open.len() > 1 && near(pages::BACK) {
            return Some((Hit::Back, false));
        }
        if let Some(foot) = o.page.foot.as_ref().filter(|_| within(KEY, x, y)) {
            return Some((foot.hit.clone(), false));
        }
        o.page.at(x, y, o.list.shown())
    }
    /// Where what `hit` does stands on the glass.
    fn place(&self, hit: &Hit) -> Option<[f32; 4]> {
        let o = self.top();
        match hit {
            Hit::Back => Some(pages::BACK),
            hit if o.page.foot.as_ref().is_some_and(|k| k.hit == *hit) => Some(KEY),
            hit => o.page.place(&self.f, hit, o.list.shown()),
        }
    }

    /// Whether what is at (x, y) takes a finger sideways itself: a name that is typed, the keys. Everywhere else on a page a finger that goes
    /// across swipes the page back.
    pub fn takes_sideways(&self, x: f32, y: f32) -> bool {
        let Some(t) = self.typing.as_ref().filter(|t| !t.done) else { return false };
        y >= t.keys.top() || t.field.over(&t.text, x, y) || self.hit(x, y).is_some_and(|h| h.0 == t.hit)
    }

    pub fn touched(&mut self, f: &Typography, kind: u16, x: f32, y: f32, t_us: u64, now: Instant) -> Option<Ask> {
        if let Some(q) = &mut self.question {
            match q.ask.touch(kind, x, y, t_us) {
                Some(Said::Yes) => {
                    q.ask.busy();
                    let (tell, hear) = mpsc::channel();
                    let (id, sys, what) = (q.id.clone(), self.sys, if q.about == About::Clear { ".clear" } else { ".remove" });
                    std::thread::spawn(move || tell.send(does_away(what, &id, sys)));
                    q.hear = Some(hear);
                }
                Some(Said::Row(n)) => self.chose(f, n, now),
                _ => {}
            }
            return None;
        }
        // (a touch that begins on the keys is theirs until it is lifted; one beside them ends the typing)
        if let Some(t) = self.typing.as_mut().filter(|t| !t.done) {
            if t.on_keys || kind == TOUCH_DOWN && y >= t.keys.top() {
                t.on_keys = kind != TOUCH_UP;
                let context = t.field.before(&t.text).to_string();
                let pressed = t.keys.touch(kind, (x * fp::SCALE) as i32, (y * fp::SCALE) as i32, &context);
                self.write(pressed, now);
                return None;
            }
            // (one on the name, or on what is taken of it, is the name's)
            if t.field.touch(&mut t.text, kind, x, y).is_some() {
                t.beside = None;
                return None;
            }
            // (one that swipes the page back takes it as it stands, with its keys: that it does not is known when it lifts, or goes up or down)
            if kind == TOUCH_DOWN {
                t.beside = None;
                if self.hit(x, y).is_none_or(|h| h.0 != Hit::Back) {
                    self.down = None;
                    if let Some(t) = &mut self.typing {
                        t.beside = Some((x, y));
                    }
                    return None;
                }
            } else if let Some((sx, sy)) = t.beside {
                if kind == TOUCH_UP || (y - sy).abs() > gesture::SLOP && (y - sy).abs() > (x - sx).abs() {
                    self.typed(now);
                }
                return None;
            }
        }
        match kind {
            TOUCH_DOWN => {
                self.touch.up();
                // (from here on the page is where the finger has it)
                self.opens.lets_go();
                let (hit, in_list) = self.hit(x, y).map_or((None, true), |(hit, scrolls)| (Some(hit), scrolls));
                let caught = in_list && self.top_mut().list.down(y, t_us, now);
                let hit = hit.filter(|_| !caught);
                if let Some(hit) = &hit {
                    // (its pictures are read meanwhile)
                    if let Hit::Open(scr) = hit {
                        if let Some(id) = scr.app() {
                            self.look.want(id, &self.looks(id));
                            if matches!(scr, Scr::App(_)) {
                                self.weigh(id);
                            }
                        }
                    }
                    self.touch.down(hit.clone());
                }
                self.down = Some(Down { at: (x, y), hit, in_list, scrolls: false });
                None
            }
            TOUCH_MOVE => {
                let mut d = self.down.take()?;
                let (dx, dy) = (x - d.at.0, y - d.at.1);
                if d.scrolls {
                    self.top_mut().list.moved(y, t_us);
                } else if d.in_list && dy.abs() > gesture::SLOP && dy.abs() > dx.abs() {
                    // (from here on the page goes with it, and nothing is pressed)
                    (d.scrolls, d.hit) = (true, None);
                    self.touch.up();
                    self.top_mut().list.moved(y, t_us);
                } else {
                    if d.in_list {
                        self.top_mut().list.sample(y, t_us);
                    }
                    if let Some([px, py, w, h]) = d.hit.as_ref().and_then(|h| self.place(h)) {
                        let off = (px - x).max(x - px - w).max(py - y).max(y - py - h);
                        // (clearly across it is a swipe, also where no page lies under this one)
                        if off > OFF || d.in_list && fp::back::across(dx, dy) { self.touch.leave() } else if self.touch.held().is_none() { self.touch.back() }
                    }
                }
                self.down = Some(d);
                None
            }
            TOUCH_UP => {
                let d = self.down.take()?;
                let pressed = self.touch.held().cloned();
                self.touch.up();
                if d.in_list {
                    self.top_mut().list.up(t_us, now);
                }
                if d.scrolls { None } else { self.does(pressed?, now) }
            }
            _ => None,
        }
    }
    /// The finger swipes the page back: nothing it touched is pressed, and the page is as it is at rest at once, for its picture.
    pub fn lets_go(&mut self, now: Instant) {
        self.touch.rest();
        if self.down.take().is_some_and(|d| d.in_list) {
            self.top_mut().list.cancel(now);
        }
    }
    /// The application `id` is to come out of `spot`, where what does `hit` stands.
    fn comes_out(&mut self, id: String, spot: Spot, hit: Hit) {
        self.touch.rest();
        self.anew.push(hit);
        self.outward = Some((id, spot));
    }
    /// A frame is on the glass, and its place is at rest there: now it does.
    pub fn leads_out(&mut self) {
        if let Some((id, spot)) = self.outward.take() {
            (self.out)(&id, spot);
        }
    }
    /// What a key does.
    fn does(&mut self, hit: Hit, now: Instant) -> Option<Ask> {
        let (sys, to) = (self.sys, self.go);
        match hit {
            Hit::Back if self.from_store && self.open.len() == 2 => {
                self.pop(now);
                to("store");
            }
            Hit::Back => return Some(Ask::Back),
            Hit::Open(scr) | Hit::From(_, scr) => return Some(Ask::Open(scr)),
            Hit::Settings(page) => {
                sys(&format!("set ui.settings {page}"));
                to("settings");
            }
            Hit::Violet => to("agent"),
            Hit::Pair => {
                sys("set ui.agent pair");
                to("agent");
            }
            Hit::Model => {
                sys("set ui.settings model");
                to("settings");
            }
            Hit::Unpair => {
                sys("set ui.settings agent");
                to("settings");
            }
            Hit::Time | Hit::Changes(_) => {
                (self.leave)("/tmp/.osstore.show", if hit == Hit::Time { "time" } else { "installed" });
                to("osstore");
            }
            Hit::Name(_) | Hit::PhoneName => self.type_in(hit, false, now),
            // (out of its row, or out of the black key of its page)
            Hit::Start(ref id) => match self.place(&hit) {
                Some(at) => self.comes_out(id.clone(), Spot { at, corner: if self.top().page.shop.is_some() { fp::studio::FOOT_CORNER } else { kit::ROW_CORNER }, edge: 0.0 }, hit),
                None => to(id),
            },
            Hit::Phone(ref id) => match self.place(&hit) {
                Some([x, y, w, _]) => {
                    fp::feel::haptic("tick");
                    self.comes_out(id.clone(), Spot { at: [x, y, w, pics::tall(w)], corner: pics::round(w), edge: pics::body(w) }, hit);
                }
                None => to(id),
            },
            Hit::Mod(id) => (self.ask)(&format!("Change {}: ", self.facts.title(&id))),
            Hit::Take(id, name) => {
                let version = self.facts.thing(&id).and_then(|t| self.facts.versions(t).into_iter().find(|v| v.name == name))?;
                match version.way {
                    // (the phone keeps the newest alone: going back is hers to do, and one reads first what she is asked)
                    Way::Violet => (self.ask)(format!("Take {} back to {}, {}", self.facts.title(&id), name.to_lowercase(), self.facts.since(version.at)).trim_end_matches(", ")),
                    // (what came out the App Store has: it opens on the app's page and fetches that one, store/src/front.rs `led`)
                    Way::Store { number, .. } => {
                        sys(&format!("set ui.store {id}@{number}"));
                        to("store");
                    }
                    Way::None => {}
                }
            }
            Hit::Store(id) => {
                sys(&format!("set ui.store {id}"));
                to("store");
            }
            Hit::Rest(id) => self.question = Some(self.rest(id)),
            Hit::Row(n) => {
                let Some(id) = self.top().scr.app().map(String::from) else { return None };
                let (it, off) = (pages::past(&self.facts, &id), self.top().list.offset());
                let at = self.opens.touch(&self.f, &it, n as usize, [off, 800.0], now, kit::still());
                self.lay(now);
                if let Some(at) = at {
                    self.top_mut().list.set(at);
                }
            }
        }
        None
    }

    // ------------------------------------------------------------ the box: the rest, and what is asked first

    /// The rest of what one does with an app, each in a row.
    fn rest(&self, id: String) -> Question {
        let (f, title) = (&self.facts, self.facts.title(&id));
        let mut rows = vec![
            (Rest::Rename, Row::new("Rename")),
            (Rest::OnHome, Row::new("On Home").switch(f.on_home.contains(&id))),
            (Rest::Permissions, Row::new("Permissions")),
            (Rest::Store, match f.in_store(&id) {
                Some(since) => Row::new("In the App Store").at(since),
                None if pages::from_store(f, &id) => Row::new("In the App Store"),
                None => Row::new("Add to the App Store"),
            }),
        ];
        if let Some(keeps) = f.keeps(&id).filter(|n| *n > 0) {
            rows.push((Rest::Clear, Row::new("Clear saved data").at(phone::exact(keeps))));
        }
        rows.push((Rest::Delete, Row::new("Delete")));
        fp::feel::haptic("press");
        let (rows, says) = rows.into_iter().unzip();
        Question { ask: Box_::list(kit::dark(), says), about: About::Rest, id, title, hear: None, rows, then: None }
    }
    /// One of them was chosen.
    fn chose(&mut self, f: &Typography, n: usize, now: Instant) {
        let Some((id, row)) = self.question.as_ref().and_then(|q| Some((q.id.clone(), *q.rows.get(n)?))) else { return };
        match row {
            Rest::OnHome => {
                let on = !self.facts.on_home.contains(&id);
                // (Home does it when it is seen again)
                self.src.wants += &format!("{} {id}\n", if on { "+" } else { "-" });
                (self.leave)(WANTS, &self.src.wants);
                if let Some(q) = &mut self.question {
                    q.ask.switched(n, on);
                }
                self.learn(now);
            }
            // (the box becomes the question)
            Rest::Clear | Rest::Delete => {
                let about = if row == Rest::Clear { About::Clear } else { About::Delete };
                let new = self.asks(f, id, about);
                if let Some(q) = &mut self.question {
                    q.about = about;
                    q.ask.turns(new.ask);
                }
            }
            Rest::Rename => self.after(Hit::Name(id)),
            Rest::Permissions => self.after(Hit::Settings("permissions")),
            Rest::Store => self.after(Hit::Store(id)),
        }
    }
    /// This is done once the box is away.
    fn after(&mut self, hit: Hit) {
        if let Some(q) = &mut self.question {
            q.then = Some(hit);
        }
    }
    /// The box is away.
    pub fn answered(&mut self, now: Instant) {
        if let Some(hit) = self.question.take().and_then(|q| q.then) {
            self.does(hit, now);
        }
    }

    fn asks(&self, f: &Typography, id: String, about: About) -> Question {
        let title = self.facts.title(&id);
        let sign = self.facts.sign(&id);
        let ask = match about {
            About::Clear => Box_::new(f, kit::dark(), format!("Clear what {title} saved?"), "The app stays, and begins anew.", "Keep", "Clear"),
            _ => Box_::new(f, kit::dark(), format!("Delete {title}?"), "What you saved in it goes with it.", "Keep", "Delete"),
        };
        fp::feel::haptic("press");
        Question { ask: ask.sign(|cv, x, y, side, ink| p::sign(cv, &sign, x, y, side, 0.0, true, ink)), about, id, title, hear: None, rows: Vec::new(), then: None }
    }
    /// What the phone answered. If the app is gone the page this was asked on goes back, and its row on the page under it closes (`closed`).
    fn heard(&mut self, f: &Typography, answer: &str) -> Option<Ask> {
        let q = self.question.as_mut()?;
        q.hear = None;
        let undo = match answer.trim() {
            "ok undo" => true,
            "ok" => false,
            why => {
                let why = why.strip_prefix("error ").unwrap_or(why).trim_end_matches('.');
                let why = if why.is_empty() { "The phone did not answer.".into() } else { format!("The phone said: {}.", why.chars().take(90).collect::<String>()) };
                q.ask.failed(f, if q.about == About::Clear { "It could not be cleared" } else { "It could not be deleted" }, &why);
                return None;
            }
        };
        q.ask.done();
        let id = q.id.clone();
        if q.about == About::Clear {
            self.src.keeps.insert(id.clone(), 0);
            self.facts.keeps_now(&id, 0);
            self.lay(violet::frame::time());
            return None;
        }
        ask::deleted(&q.id, &q.title, undo);
        self.gone = Some((id.clone(), q.title.clone()));
        (self.top().scr == Scr::App(id)).then_some(Ask::Back)
    }
    /// Its page has gone: its row closes, and the others move up.
    pub fn closed(&mut self, now: Instant) {
        let Some((id, _)) = self.gone.clone().filter(|(id, _)| self.facts.installed.contains(id)) else { return };
        let at = self.top().page.find(&Hit::Open(Scr::App(id))).map(|q| (q.at[1], q.at[3] + kit::GAP));
        self.read(now);
        if let Some((y, h)) = at.filter(|_| !kit::still() && !self.top().page.put.is_empty()) {
            let mut m = Motion::at(h);
            m.aim_at(0.0, now);
            self.gap = Some((y, m));
        }
    }
    /// Somebody touched what the top edge says: Undo.
    pub fn edge(&mut self, now: Instant) {
        for (key, what) in violet::top::answers() {
            if ask::is_undo(&key, &what) {
                let Some((id, title)) = self.gone.take() else { continue };
                let answer = (self.sys)(&format!("install-app .undo {id}"));
                println!("myviolet: take {id} back -> {}", answer.trim());
                if answer.trim() == "ok" { ask::is_back(&id, &title) } else { ask::too_late() }
                self.read(now);
            }
        }
    }

    // ------------------------------------------------------------ one frame

    /// Everything a frame further. What moved: all of the page, or parts of it (`Moves`, and what `touch` still holds). `stands`: no page is on
    /// its way.
    pub fn step(&mut self, f: &Typography, stands: bool, now: Instant) -> (bool, Moves, Option<Ask>) {
        let mut all = self.top().list.moving();
        self.top_mut().list.step(now);
        if let Some(along) = self.opens.step(now) {
            self.lay(now);
            if let Some(at) = along {
                self.top_mut().list.set(at);
            }
            all = true;
        }
        if let Some((_, m)) = &mut self.gap {
            m.advance(now, &CLOSES, 0.2);
            if !m.moving() {
                self.gap = None;
            }
            all = true;
        }
        if let Some(t) = &mut self.typing {
            if t.keys.moving() {
                t.keys.advance(now);
                let off = t.way.0 + (t.way.1 - t.way.0) * t.keys.up();
                let gone = !t.keys.in_view();
                if gone {
                    self.typing = None;
                }
                self.lay(now);
                self.top_mut().list.set(off);
                all = true;
            }
        }
        let mut moves = self.life.borrow_mut().step(&self.facts, self.top().page.full(), (stands, self.top().scr == Scr::First), now);
        moves.looks = self.look.come();
        self.keys = self.touch.stepped(now);
        self.keys.append(&mut self.anew);
        // (how much it keeps came late)
        all |= self.weighed(Duration::ZERO, Some(now));
        let answer = self.question.as_ref().and_then(|q| q.hear.as_ref()).and_then(|h| match h.try_recv() {
            Ok(answer) => Some(answer),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(String::new()),
        });
        let ask = answer.and_then(|a| self.heard(f, &a)).or(std::mem::take(&mut self.leaves).then_some(Ask::Back));
        (all, moves, ask)
    }
    /// The next frame is wanted at once.
    pub fn moving(&self) -> bool {
        self.top().list.moving() || self.opens.moving() || self.gap.is_some() || self.look.fades() || self.typing.as_ref().is_some_and(|t| t.keys.moving()) || self.life.borrow().wants(violet::frame::time())
    }
    /// How long until something changes without a touch.
    pub fn due(&self) -> Duration {
        let keys = self.typing.as_ref().and_then(|t| t.keys.next_tick()).map(|at| at.saturating_duration_since(Instant::now()));
        let name = self.typing.as_ref().filter(|t| !t.done).map(|t| t.field.wait());
        let hears = self.question.as_ref().and_then(|q| q.hear.as_ref()).map(|_| Duration::from_millis(50));
        let looks = (self.look.waits() || self.weighs.is_some()).then_some(Duration::from_millis(16));
        [keys, name, hears, looks].into_iter().flatten().fold(Duration::from_millis(1000), Duration::min)
    }

    /// What page `n` of those that are open is drawn with.
    pub fn pen<'a>(&'a self, f: &'a Typography, n: usize, now: Instant) -> Pen<'a> {
        let front = n + 1 == self.open.len();
        Pen {
            f,
            touch: &self.touch,
            life: &self.life,
            look: &self.look,
            at: now.saturating_duration_since(self.open[n].came).as_secs_f64(),
            now,
            typed: self.typing.as_ref().filter(|t| front && !t.done).map(|t| Typed { hit: &t.hit, text: &t.text }),
            gap: self.gap.as_ref().filter(|_| front).map_or((f32::MAX, 0.0), |(y, m)| (*y, m.value)),
        }
    }
}

fn within([left, top, w, h]: [f32; 4], x: f32, y: f32) -> bool {
    (left..left + w).contains(&x) && (top..top + h).contains(&y)
}

/// Delete an app (`.remove`), or what it keeps (`.clear`); what the phone answers. The first time it asks whether My Violet may (`why` in manifest.txt).
fn does_away(what: &str, id: &str, sys: fn(&str) -> String) -> String {
    for _ in 0..600 {
        match sys("consent install-apps").trim() {
            "pending" => std::thread::sleep(Duration::from_millis(100)),
            "deny" => return "error you did not allow My Violet to do that".into(),
            _ => break,
        }
    }
    sys(&format!("install-app {what} {id}{}", if what == ".remove" { " undo" } else { "" }))
}
