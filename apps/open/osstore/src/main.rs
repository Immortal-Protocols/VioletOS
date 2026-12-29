//! The OS Store: changes to Violet that people made, from how the volume looks to a whole system. Install one
//! and the paired Mac builds this phone's system again with it (tools/os_store.py); one restart and it runs.
//! Everything can be taken out again, and Time Machine goes back to any list the phone has had. What comes with the phone in more than
//! one form (icon sets, the control center, how Violet comes) is in it as well, is put on at once, and can be tried until the phone is
//! locked (ships.rs).
//!
//! docs/os-store.md is how it works, docs/design/os-store/settled.md what its owner chose. The pages are in
//! app.rs, what they are made of in violet::shop (the App Store's too), the store's list in data.rs and net.rs, the talk
//! with the Mac in job.rs.
mod app;
mod board;
mod data;
mod edit;
mod front;
mod hub;
mod job;
mod net;
#[path = "../../missions/src/pic.rs"]
#[allow(dead_code)]
mod pic;
#[cfg(test)]
mod phone;
mod seam;
mod ships;
mod time;
mod turns;
mod wall;
mod wants;

use app::{App, Ask, Scr};
use data::{Index, Installed};
use job::State;
use net::{Got, Net};
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};
use turns::{Touched, Turns};
use wants::Wants;
use violet::{
    device::{self, TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP},
    faceplate::{self as fp, scroll, tokens::spring, Typography, SCALE},
    keyboard::{self, Key},
    shop::{meter, pics, stars::Stars, worn},
    Fonts, Screen,
};

/// The stars this phone gave.
const STARS: &str = "/data/osstore.stars";

struct Live {
    net: Net,
    watch: job::Watch,
    /// What the Agent said last, and whether the pages have heard it.
    said: job::Said,
    heard: bool,
    opened: Instant,
    /// The store was asked for its list; and when it could not be reached for that.
    asked: Option<Instant>,
    failed: Option<Instant>,
    /// The restart was asked for.
    left: Instant,
    /// Pictures that came while one page slid over another: both are drawn already, so they wait until it stands.
    late: Vec<(String, pics::Picture)>,
    /// A picture came for the page of a change that is open: it fades in on its phone, and nothing else of the page is another.
    pictured: bool,
    /// Which pictures the pages want.
    wants: Wants,
}

/// A restart takes no longer; if none came until then, the page offers it again.
const LEAVES: Duration = Duration::from_secs(40);
/// So long the Mac may take to write down what was changed on a page.
const ANSWERS: Duration = Duration::from_secs(25);

impl Live {
    /// What came from the store or the Agent since. True when a page looks different now.
    fn poll(&mut self, app: &mut App, f: &Typography, slides: bool) -> bool {
        let mut new = false;
        // (it is asked again by and by, as the App Store does, while that is to be read: the phone may just be joining its network)
        if self.failed.is_some_and(|at| at.elapsed() > Duration::from_secs(6)) {
            self.failed = None;
            self.net.list();
        }
        if !slides {
            let alone = self.fades(app);
            for (path, pic) in std::mem::take(&mut self.late) {
                app.came(f, path, pic);
                (new, self.pictured) = (new || !alone, true);
            }
        }
        while let Ok(got) = self.net.got.try_recv() {
            let got = match got {
                Got::Picture(path, pic) if slides => {
                    self.late.push((path, pic));
                    continue;
                }
                got => got,
            };
            // (a large picture is on none of the phones of the first page: that is not drawn again for it)
            let fades = matches!(got, Got::Picture(..)) && self.fades(app);
            self.pictured |= fades;
            new |= !fades && !matches!(&got, Got::Picture(path, _) if app.scr() == Scr::Main && path.ends_with(ships::LARGE));
            match got {
                Got::List(Ok(list)) => {
                    self.net.busy = false;
                    app.error.clear();
                    if !app.knows(&list) {
                        app.stars.listed();
                        app.learn(list);
                        faces(app);
                    }
                    app.loading = false;
                }
                Got::List(Err(why)) => {
                    self.net.busy = false;
                    println!("osstore: {why}");
                    app.error = why;
                    app.loading = false;
                    // (it is asked again when somebody sees the store: Home starts it behind itself after a restart, before the phone is on any network)
                    self.asked = None;
                    self.failed = Some(Instant::now());
                }
                Got::Picture(path, pic) => app.came(f, path, pic),
                Got::NoPicture => {}
                Got::About(repo, a) => {
                    app.abouts.insert(repo, a);
                }
                Got::Board(raw) => {
                    if let Some(v) = board::parse(&raw) {
                        if v != app.people {
                            board::keep(&raw);
                            app.people = v;
                            faces(app);
                        }
                    }
                }
            }
        }
        self.watch.every(if app.job.going() || app.keeping.is_some() { 200 } else { 1200 });
        while let Ok(said) = self.watch.got.try_recv() {
            new |= said.paired != app.paired;
            app.paired = said.paired;
            (self.said, self.heard) = (said, false);
        }
        if !self.heard && !(app.job.state == State::Leaving && self.left.elapsed() < LEAVES) || app.job.state == State::Leaving && self.left.elapsed() >= LEAVES {
            self.heard = true;
            new |= app.stars.hear();
            new |= self.agent(app);
        }
        if app.keeping.is_some_and(|at| at.elapsed() >= ANSWERS) {
            (app.keeping, app.goes) = (None, false);
            app.job.state = State::Failed;
            app.job.message = "Your Mac does not answer. Is Violet Agent open there?".into();
            new = true;
        }
        if new {
            app.follow(f);
            app.fit(f);
        }
        new
    }

    /// A picture that comes now is drawn where its phone is, by itself (`App::flow`).
    fn fades(&self, app: &App) -> bool {
        matches!(app.scr(), Scr::Item(_)) && !app.still
    }

    /// What the Agent wrote: how far the job is, and what was made on the Mac.
    fn agent(&mut self, app: &mut App) -> bool {
        // (on its way out: the Agent may be gone already, and what it had written with it)
        if app.job.state == State::Leaving && self.left.elapsed() < LEAVES {
            return false;
        }
        let (job, mine) = (self.said.job.clone(), self.said.mine.clone());
        let new = job != app.job || mine != app.mine;
        if job.state == State::Published && app.job.state != State::Published {
            self.net.list();
        }
        if app.heard(job) {
            publish(app);
        }
        if mine != app.mine {
            app.made(mine);
        }
        new
    }

    /// The store has stood there for a moment: what is only made ahead waits until its opening movement is over.
    fn settled(&self) -> bool {
        self.opened.elapsed() > Duration::from_millis(700)
    }

    /// The pictures of the phones on the page, and of the moments behind them.
    fn pictures(&mut self, app: &mut App, f: &Typography, asof: u32) {
        if app.scr() == Scr::Main && self.settled() && !app.front.moving() {
            app.deepen(false);
        }
        if app.scr() == Scr::Time {
            app.deepen(false);
        }
        // (of the first page worked out when something of it is another, not for every picture of a movement)
        let Some([near, soon]) = self.wants.now(app, f, asof, violet::frame::time()) else { return };
        let all: Vec<String> = near.iter().chain(&soon).cloned().collect();
        let far = pics::trim(&mut app.pics, &all);
        self.net.gone(&far);
        self.net.only(&near);
        for p in &near {
            self.net.picture(p);
        }
        for p in &soon {
            self.net.soon(p);
        }
    }

    /// The store is seen again.
    fn seen(&mut self, app: &mut App, f: &Typography) {
        fp::refresh();
        app.me = board::me();
        data::look_where();
        app.now = data::here(time::now());
        app.tried = worn::tried();
        app.installed = Installed::read(app.tried.as_ref());
        // (something was taken back at the phone's top edge or stayed after it was tried, whenever that was; or was changed in Settings)
        let last = app.time.moments().first().map_or(0, |m| m.at);
        let at = worn::turned_at().filter(|at| (last..=time::now()).contains(at)).unwrap_or_else(time::now);
        app.worn(f, at);
        self.opened = Instant::now();
        (self.said, self.heard) = (job::Said::now(), true);
        app.paired = self.said.paired;
        self.agent(app);
        // (Home leads here when a new Violet is without what was on the phone: home/src/changed.rs; My Violet to all that is on it; the agent to what it has just
        // made: agent/src/pages/act.rs)
        const SHOW: &str = "/tmp/.osstore.show";
        if let Ok(to) = std::fs::read_to_string(SHOW) {
            let _ = std::fs::remove_file(SHOW);
            app.led(f, &to);
        }
        if self.asked.is_none_or(|t| t.elapsed() > Duration::from_secs(60)) {
            self.asked = Some(Instant::now());
            // (what went wrong the last time is not said any more while it is asked again)
            app.loading |= !app.error.is_empty();
            app.error.clear();
            self.failed = None;
            self.net.again(&app.pics);
            self.net.list();
            self.net.board();
            self.count_me(app);
        }
        job::ask("mine", "");
    }

    /// What runs here now is one install more, told once a change.
    fn count_me(&self, app: &App) {
        const FILE: &str = "/data/osstore.counted";
        let mut told = std::fs::read_to_string(FILE).unwrap_or_default();
        let had = told.len();
        for c in &app.installed.changes {
            // (what is only on this Mac is in no store to be counted, and nobody counts what came with the phone)
            if !c.at.repo.starts_with("made/") && !ships::is(&c.at.repo) && !told.lines().any(|l| l == c.at.repo) {
                self.net.installed(&c.at.repo);
                self.net.tell("/installed", format!("{{\"repo\":{},\"phone\":\"{}\"}}", violet::agent::quote(&c.at.repo), phone()));
                told += &format!("{}\n", c.at.repo);
            }
        }
        if told.len() > had {
            let _ = std::fs::write(FILE, told);
        }
    }
}

/// What was made goes into the store, as its page stands.
fn publish(app: &mut App) {
    job::ask("publish", &format!("\"id\":{}", violet::agent::quote(&app.job.about)));
    app.job.state = State::Asked;
    app.job.pct = 0;
}

fn faces(app: &mut App) {
    let mut names: Vec<&str> = app.people.iter().map(|p| p.name.as_str()).chain(app.index.items.iter().map(|i| i.by.as_str())).collect();
    names.sort();
    names.dedup();
    app.faces = pic::Faces::new(names.into_iter());
}

fn main() {
    // (its pages are drawn in the light's greys; in the dark each is exchanged as it is drawn)
    fp::look::dark_by_exchange();
    fp::look::by_day();
    let mut scr = Screen::open().expect("display");
    let events = violet::events().expect("input");
    let f = Typography::load();
    let fonts = Fonts::load();
    let index = net::kept().and_then(|t| Index::parse(&t)).unwrap_or_default();
    let tried = worn::tried();
    let mut app = App::new(index, Installed::read(tried.as_ref()));
    app.tried = tried;
    app.bring(ships::items());
    app.time = time::Time::load(&app.installed, time::began(&app.installed.id));
    app.people = board::first();
    app.stars = Stars::load(STARS);
    app.still = fp::look().settings.is("reduce", "on");
    // (the phone as Violet comes: for a moment without any change)
    if let Some(home) = ships::picture("home") {
        app.pics.insert("home".into(), home);
    }
    let said = job::Said::now();
    let mut live = Live { net: Net::start(), watch: job::Watch::start(&said), said, heard: false, opened: Instant::now(), asked: None, failed: None, left: Instant::now(), late: Vec::new(), pictured: false, wants: Wants::default() };
    live.seen(&mut app, &f);
    faces(&mut app);
    #[cfg(target_os = "macos")]
    scene(&mut app, &f);
    app.fit(&f);
    println!("osstore: ready");
    run(&mut scr, &events, &f, &fonts, &mut app, &mut live);
}

/// On the Mac, a page to begin with: OSSTORE_SCENE=item:3, cat:0, time … (tools/violet_dev.py mac osstore --scene …).
#[cfg(target_os = "macos")]
fn scene(app: &mut App, f: &Typography) {
    let Ok(all) = std::env::var("OSSTORE_SCENE") else { return };
    fn n_of(s: &str) -> &str {
        s.split_once(':').map_or("", |s| s.1)
    }
    app.fit(f);
    for s in all.split(',') {
        let (name, n) = s.split_once(':').unwrap_or((s, "0"));
        let n: u16 = n.parse().unwrap_or(0);
        match name {
            "board" => app.open(f, Scr::Board),
            "had" => app.open(f, Scr::Had),
            "kind" => app.front.strip.put(n as usize),
            "bar" => drop(app.act(f, app::Hit::Kinds)),
            "item" => app.open(f, Scr::Item(n)),
            "person" => app.open(f, Scr::Person(n)),
            "add" => app.open(f, Scr::Add),
            "working" => app.open(f, Scr::Working),
            "page" => app.open(f, Scr::Page),
            "edit" => app.open(f, Scr::Edit),
            "search" => {
                drop(app.act(f, app::Hit::Search));
                n_of(s).chars().for_each(|c| app.typed_key(f, Key::Typed(c)));
                app.front.find.keyboard.stand();
                app.front.settle();
            }
            "time" => {
                app.time.start(n as usize);
                app.open(f, Scr::Time);
            }
            "ask" => drop(app.act(f, app::Hit::Go)),
            "off" => {
                app.fit(f);
                app.list().set(n as f32);
            }
            _ => {}
        }
    }
}

/// A failure is read once: with its page it goes.
fn put_away(app: &mut App) {
    let its_page = match app.scr() {
        Scr::Item(i) => app.item(i).is_some_and(|t| t.repo == app.job.about),
        Scr::Working | Scr::Page | Scr::Time => true,
        _ => false,
    };
    if its_page && matches!(app.job.state, State::Failed | State::Published) {
        job::ask("cancel", "");
        app.job = job::Job::default();
    }
}

/// Whether something on the page moves by itself: its signs, the ring in a key, the caret, what is going on.
fn alive(app: &App) -> bool {
    !app.still && !matches!(app.scr(), Scr::Time | Scr::Full) || typing(app) || app.scr() == Scr::Edit && app.edit.taking.is_some()
}

fn typing(app: &App) -> bool {
    app.scr() == Scr::Main && app.front.typing() || app.scr() == Scr::Edit && app.edit.typing()
}

/// The keyboard that is up.
fn keys(app: &mut App) -> Option<&mut keyboard::Keyboard> {
    match app.scr() {
        Scr::Main => Some(&mut app.front.find.keyboard),
        Scr::Edit => app.edit.keyboard.as_mut(),
        _ => None,
    }
}

/// A key that was typed; where the list has to go for what is written to stay in sight.
fn typed(app: &mut App, f: &Typography, key: Key) -> Option<Ask> {
    if app.scr() == Scr::Main {
        // (what a letter moves, moves from now on)
        pics::begins();
        app.typed_key(f, key);
        return None;
    }
    app.edit.key(key);
    app.fit(f);
    let (off, to) = (app.list_ref().offset(), if app.edit.typing() { app.edit.reach(f, app.list_ref().offset()) } else { app.list_ref().offset() });
    ((to - off).abs() > 0.5).then_some(Ask::Glide(to))
}

/// What of the screen has to be drawn anew.
#[derive(Clone, Copy, PartialEq)]
enum Draw {
    Nothing,
    /// The phones and the wheel of Time Machine.
    Wheel,
    /// Keys and rows under a finger, or a key that fetches something, with its picture.
    Keys,
    All,
}

/// So much of a turn may have gone by when a part more of a page that opens is begun: it is over with that well before the next picture.
const SPARE: Duration = Duration::from_millis(5);

/// That page is in front from now on.
fn opens(app: &mut App, live: &mut Live, turns: &Turns, f: &Typography, to: Scr) {
    app.open(f, to);
    if let (Scr::Item(i), true) = (to, app.index.github) {
        if let Some(repo) = app.item(i).filter(|t| t.public()).map(|t| t.repo.clone()) {
            live.net.about(&repo);
        }
    }
    live.pictures(app, f, turns.asof);
}

#[allow(clippy::too_many_lines)]
fn run(scr: &mut Screen, events: &violet::Events, f: &Typography, fonts: &Fonts, app: &mut App, live: &mut Live) {
    let mut c = scr.canvas();
    let mut turns = Turns::begin();
    let (mut draw, mut active, mut on_keys) = (Draw::All, true, false);
    let mut breath = Instant::now();
    // the list on its way somewhere: to the forks, to the line that is written
    let mut glide: Option<(f32, f32, Instant)> = None;
    // whether a key moves, and where one was larger or darker in the last frame
    let (mut keyed, mut rooms) = (false, Vec::new());
    let mut began = Instant::now();
    // the next frame was said to be due as the loop went to sleep (`due` says "now" once for each)
    let mut said = false;
    // whether the keyboard of the search was drawn where nobody saw it
    let mut warm = false;
    loop {
        // (all of it is there: it comes in from this picture on)
        if let Some(to) = turns.coming().filter(|_| active && turns.may_set_out()) {
            meter::part("opens", || {
                opens(app, live, &turns, f, to);
                turns.sets_out(app, violet::frame::time());
            });
        }
        if meter::part("poll", || live.poll(app, f, turns.pages.on_its_way() || turns.coming().is_some() || app.front.beside())) {
            draw = Draw::All;
            turns.asof += 1;
        }
        turns.asof += u32::from(std::mem::take(&mut live.pictured));
        // (the page under this one is drawn ahead, a part a turn, while nothing moves)
        let (mut more, mut waits) = (false, Duration::ZERO);
        let said_so = std::mem::take(&mut said);
        let now = violet::frame::time();
        // (the page that is about to come in, or that a finger which is down would open)
        let next = turns.coming().or_else(|| app.leads_to()).filter(|_| active && !turns.pages.on_its_way() && !app.list_ref().tracking());
        if active {
            meter::part("pictures", || live.pictures(app, f, turns.asof));
            if app.list_ref().moving() {
                app.list().step(now);
                draw = Draw::All;
            }
            // (on a page that is on its way its keys are part of its picture; once more when they have come to rest)
            if !turns.pages.on_its_way() {
                let was = std::mem::replace(&mut keyed, app.flow(now));
                if was || keyed {
                    draw = if draw == Draw::Nothing { Draw::Keys } else { Draw::All };
                }
            }
            if app.closes() {
                app.fit(f);
                draw = Draw::All;
            }
            // (`rests`: nothing asks for a picture but what moves on the first page by itself)
            let rests = draw == Draw::Nothing;
            if app.scr() == Scr::Main && !turns.pages.on_its_way() && app.goes_on(f, now) {
                draw = Draw::All;
            }
            if app.turn.moving() {
                app.turn.advance(now, &spring::MOVE, 0.002);
                draw = Draw::All;
            }
            if goes_through_time(app) {
                app.time.advance(now);
                draw = if matches!(draw, Draw::All | Draw::Keys) || app.time.part().is_none() { Draw::All } else { Draw::Wheel };
                if app.time.left() {
                    app.time.start(0);
                    draw = Draw::All;
                }
            }
            // (phones come that were made meanwhile)
            if app.scr() == Scr::Time && (app.time.came() || is_now(app, f)) {
                draw = Draw::All;
            }
            if app.scr() == Scr::Edit && app.edit.moving() {
                app.edit.advance(now);
                if let Some(off) = app.edit.went.take() {
                    app.list().set(off);
                    app.fit(f);
                }
                draw = Draw::All;
            }
            if let Some((from, to, at)) = glide {
                let t = (now.saturating_duration_since(at).as_secs_f32() / 0.45).min(1.0);
                app.list().set(from + (to - from) * fp::spring::ease(t));
                glide = (t < 1.0).then_some((from, to, at));
                draw = Draw::All;
            }
            if typing(app) {
                let (pressed, redraw) = keys(app).map_or((Vec::new(), false), |k| k.tick());
                if redraw || !pressed.is_empty() {
                    draw = Draw::All;
                }
                for k in pressed {
                    if let Some(Ask::Glide(to)) = typed(app, f, k) {
                        glide = Some((app.list_ref().offset(), to, now));
                    }
                }
                let (moves, took) = app.written().map_or((false, false), |(field, text, keys)| (field.step(text, keys), field.took()));
                if moves {
                    draw = if draw == Draw::Nothing { Draw::Keys } else { Draw::All };
                }
                if took {
                    app.cancel_touch();
                }
            }
            // (on the panel's grid, however many touches came since the last frame, while a page is on its way or a finger scrolls one)
            let goes = turns.pages.on_its_way() || app.list_ref().tracking() || app.time.held();
            waits = if goes && !said_so { violet::frame::due() } else { Duration::ZERO };
            if !waits.is_zero() {
            } else if turns.pages.on_its_way() {
                if meter::part("way", || turns.frame(app, f, fonts, &mut c, now)) {
                    meter::part("show", || scr.show_all(&c));
                }
                if !turns.pages.on_its_way() {
                    if turns.stands_as_it_came() {
                        // (what is on the glass is that page: only its signs begin to move)
                        rooms.clear();
                        breath = Instant::now();
                    } else {
                        draw = Draw::All;
                    }
                }
            } else if draw != Draw::Nothing && app.scr() == Scr::Main && app.front.beside() && !app.time.through() {
                // (two of the first pages side by side: each is drawn once, where the pages over them are drawn otherwise)
                turns.pages.have();
                turns.spoilt();
                meter::part("beside", || app.draw_beside(&mut c, f, fonts, [&mut turns.pages.top, &mut turns.pages.under], turns.asof));
                fp::home_indicator(&mut c);
                turns.pages.spoilt();
                rooms.clear();
                scr.show_all(&c);
                draw = Draw::Nothing;
                breath = Instant::now() + again(app);
            } else if draw != Draw::Nothing {
                let (now_in, glass) = (app.rooms_if(f, draw == Draw::All && !keyed), c.bounds());
                // (what moves in the first page over a keyboard that stands, or at its foot: only that)
                let over = (app.scr() == Scr::Main && !app.time.through() && draw == Draw::All && rests).then(|| app.front.part()).flatten();
                let parts = match (draw, &now_in) {
                    (Draw::All, _) if over.is_some() => over.map(|[y0, y1]| violet::Rect::new(0, y0, violet::W as i32, y1)).into_iter().collect(),
                    (Draw::Wheel, _) => vec![app.time.part().unwrap_or(glass)],
                    (Draw::Keys, Some(now)) => now.iter().chain(&rooms).copied().collect(),
                    _ => vec![glass],
                };
                let mut all = violet::Rect::new(0, 0, 0, 0);
                for part in parts.into_iter().map(|r| r.intersect(glass)).filter(|r| !r.is_empty()) {
                    c.set_clip(part);
                    if app.time.through() {
                        // (a finger scrolls the page already that comes out of Time Machine)
                        if app.scr() != Scr::Time && app.list_ref().moving() {
                            app.draw(&mut turns.pages.under, f, fonts);
                        }
                        meter::part("through", || app.draw_through(&mut c, f, &turns.pages.under));
                        all = part;
                        continue;
                    }
                    meter::part("page", || app.draw(&mut c, f, fonts));
                    all = if all.is_empty() { part } else { all.union(part) };
                }
                c.reset_clip();
                rooms = now_in.unwrap_or_default();
                if !all.is_empty() {
                    scr.show(&c, all);
                }
                draw = Draw::Nothing;
                breath = Instant::now() + again(app);
            } else if Instant::now() >= breath {
                if alive(app) {
                    let part = meter::part("signs", || app.breathe(&mut c, f, fonts));
                    if !part.is_empty() {
                        violet::frame::paced();
                        scr.show(&c, part);
                    }
                }
                // (on the canvas of the page in front, whose picture is the glass's own when it is wanted)
                if live.settled() && next.is_none() {
                    turns.spoilt();
                    meter::part("rehearsal", || {
                        turns.pages.have();
                        // (its letters are read from their files once: not in the picture in which it comes up)
                        if app.scr() == Scr::Main && !std::mem::replace(&mut warm, true) {
                            app.front.find.keyboard.draw_grey(&mut turns.pages.top, fonts);
                            violet::shop::turn::warms();
                            app.front.spoilt();
                        } else if app.rehearse(&mut turns.pages.top, f) {
                            app.front.spoilt();
                        } else if app.scr() == Scr::Main && app.stack.is_empty() {
                            turns.pages.spoilt();
                            app.ready(f, [&mut turns.pages.top, &mut turns.pages.under], turns.asof);
                        }
                    });
                }
                breath = Instant::now() + again(app);
            } else if next.is_none() {
                more = meter::part("ahead", || turns.ahead(app, f, fonts));
            }
            // a page that opens is drawn a part at a time, in what is left of each turn: before the finger lifts, and what is missing then before it sets out
            if let Some(to) = next {
                let mut comes = turns.coming().is_some();
                while comes || began.elapsed() < SPARE {
                    comes = false;
                    more = meter::part("opens", || if turns.coming().is_some() { !turns.goes_on(app, f, fonts, &c) } else { turns.prepares(app, f, fonts, to) });
                    if !more {
                        break;
                    }
                }
            }
        }
        let moving = turns.pages.on_its_way() || turns.may_set_out() || draw != Draw::Nothing || glide.is_some() || app.turn.moving() || app.list_ref().moving() || keyed || goes_through_time(app) || app.scr() == Scr::Main && app.front.moving() || (app.scr() == Scr::Edit && app.edit.moving());
        // (`moving` is also a light that runs through a row for as long as the Mac works)
        pics::moves(active && (turns.pages.on_its_way() || next.is_some() || app.scr() == Scr::Main && app.front.moving() || app.turn.moving() || goes_through_time(app)), app.list_ref().moving() || app.list_ref().tracking());
        let timeout = if !active {
            Duration::from_secs(2)
        } else if !waits.is_zero() {
            waits
        } else if turns.pages.held() && !turns.pages.wants(violet::frame::time()) {
            Duration::from_millis(400)
        } else if moving {
            let due = violet::frame::due();
            said = due.is_zero();
            due
        } else if more {
            Duration::ZERO
        } else {
            let wait = if alive(app) { breath.saturating_duration_since(Instant::now()) } else { Duration::from_millis(400) };
            let next = if typing(app) { keys(app).and_then(|k| k.next_tick()) } else { None }.map(|t| t.saturating_duration_since(Instant::now()));
            let next = next.into_iter().chain(app.written().and_then(|w| w.0.due())).min();
            next.map_or(wait, |k| wait.min(k)).min(if live.net.busy || app.job.going() || app.keeping.is_some() { Duration::from_millis(100) } else { Duration::from_millis(400) })
        };
        meter::turn("osstore", began);
        let mut next = match events.recv_timeout(timeout) {
            Ok(e) => Some(e),
            Err(RecvTimeoutError::Timeout) => None,
            Err(_) => return,
        };
        began = Instant::now();
        while let Some(e) = next {
            next = events.try_recv().ok();
            if e.kind == device::LIFECYCLE && e.value == device::FOCUS_LOST {
                active = false;
                if let Some((field, ..)) = app.written() {
                    field.cancel();
                }
                app.cancel_touch();
                if let Some(k) = keys(app) {
                    k.cancel();
                }
                turns.pages.cancel();
                turns.pages.stop();
                continue;
            }
            if e.focus_gained() {
                active = true;
                app.time.seen();
                live.seen(app, f);
                app.stands(app.scr());
                app.fit(f);
                draw = Draw::All;
                turns.asof += 1;
                // (another first page is tried, or gone back from: it is seen there)
                if app.another_front() {
                    turns.shows_the_front(app, f, fonts, &c, violet::frame::time());
                }
                continue;
            }
            if !active {
                continue;
            }
            let mut ask = None;
            if matches!(e.kind, TOUCH_DOWN | TOUCH_MOVE | TOUCH_UP) {
                let t_us = scroll::stamp(e.t_us, Instant::now());
                let (x, y) = (e.x as f32 / SCALE, e.y as f32 / SCALE);
                if e.kind == TOUCH_DOWN {
                    glide = None;
                    app.edit.room.stops();
                }
                // (whoever touches it again does not wait for it: it is on its way with this)
                if let Some(to) = turns.coming().filter(|_| e.kind == TOUCH_DOWN) {
                    opens(app, live, &turns, f, to);
                    turns.opens(app, f, fonts, &c, violet::frame::time());
                }
                // (the page that comes out of Time Machine is not there yet)
                if app.scr() != Scr::Time && app.time.through() && app.time.early() {
                    continue;
                }
                if turns.touched(app, f, fonts, &c, Touched { kind: e.kind, x, y, t_us }, violet::frame::time()) {
                    // (a page is pushed aside with the finger that was on a key: the keyboard hears nothing more of it)
                    if std::mem::take(&mut on_keys) {
                        keys(app).into_iter().for_each(|k| k.cancel());
                    }
                    continue;
                }
                // a touch that begins on the keyboard is the keyboard's until it lifts
                if typing(app) && (on_keys || (e.kind == TOUCH_DOWN && e.y >= keyboard::TOP)) {
                    on_keys = e.kind != TOUCH_UP;
                    let context = app.written().map_or(String::new(), |(field, text, _)| field.before(text).to_string());
                    let pressed = keys(app).map_or(Vec::new(), |k| k.touch(e.kind, e.x, e.y, &context));
                    // (a finger that only rests there changes nothing one could see)
                    if pressed.is_empty() && keys(app).is_some_and(|k| k.is_drawn()) {
                        continue;
                    }
                    for k in pressed {
                        ask = typed(app, f, k).or(ask);
                    }
                    // (the first page has fitted itself as something was typed)
                    if app.scr() != Scr::Main {
                        app.fit(f);
                    }
                    draw = Draw::All;
                } else {
                    let was = (app.pressed, app.scr());
                    ask = app.touch(f, e.kind, x, y, t_us);
                    // (a finger on the wheel moves the wheel and nothing else)
                    let wheel = app.scr() == Scr::Time && was == (None, Scr::Time) && app.pressed.is_none() && ask.is_none() && app.time.part().is_some();
                    if app.quiet {
                        keyed = true;
                    } else {
                        draw = if wheel && !matches!(draw, Draw::All | Draw::Keys) { Draw::Wheel } else { Draw::All };
                    }
                }
            } else if let Some(key) = keyboard::from_event(&e) {
                if typing(app) {
                    ask = typed(app, f, key);
                    app.fit(f);
                    draw = Draw::All;
                }
            }
            let Some(ask) = ask else { continue };
            let now = violet::frame::time();
            if let Ask::Open(to) = ask {
                if to != Scr::Time && !turns.pages.on_its_way() {
                    // (from the finger's lifting on it is late, not from the picture in which it came down)
                    violet::frame::nothing_new();
                    turns.asks_for(to);
                    continue;
                }
            }
            // (whatever it is, the page under this one may say it too)
            turns.asof += 1;
            match ask {
                Ask::Open(Scr::Time) => {
                    turns.enters(&c);
                    app.open(f, Scr::Time);
                    live.pictures(app, f, turns.asof);
                    app.time.enters(app.still);
                    draw = Draw::All;
                }
                Ask::Close if app.scr() == Scr::Time => {
                    turns.under(app, f, fonts);
                    put_away(app);
                    app.time.leaves(app.still);
                    app.stack.pop();
                    app.stands(app.scr());
                    app.fit(f);
                    draw = Draw::All;
                }
                Ask::Open(to) => {
                    opens(app, live, &turns, f, to);
                    turns.opens(app, f, fonts, &c, now);
                }
                Ask::Close | Ask::Keep => {
                    if ask == Ask::Keep {
                        if let Some(changed) = app.keep() {
                            app.keeping = job::ask("words", &changed).then(Instant::now);
                        }
                    }
                    if app.stack.is_empty() {
                        continue;
                    }
                    turns.takes(app, f, fonts, &c, now);
                    turns.leaves(app, f, 0.0, now);
                }
                Ask::Build { how, about, title, list } => {
                    if app.job.going() {
                        continue;
                    }
                    let q = violet::agent::quote;
                    let sent = job::ask("build", &format!("\"how\":{},\"about\":{},\"title\":{},\"list\":{}", q(how), q(&about), q(&title), job::list(&list)));
                    app.job = job::Job { state: if sent { State::Asked } else { State::Failed }, how: how.into(), about, title, message: if sent { String::new() } else { "Violet’s Agent is not running. Open Violet and try again.".into() }, ..Default::default() };
                    app.fit(f);
                }
                Ask::Wear(form, off) => {
                    app.wear(f, &[form], off, true);
                    fp::feel::haptic("success");
                    draw = Draw::All;
                    if app.another_front() {
                        turns.shows_the_front(app, f, fonts, &c, now);
                    }
                }
                Ask::WearAgain(forms) => {
                    app.time.becomes_the_glass(forms, app.still);
                    draw = Draw::All;
                }
                Ask::Try(repo) => ships::tries(&repo, app.tried.as_ref()),
                Ask::Ends(stays) => {
                    // (one that goes goes as Home has done it: then the look is another, above)
                    let front = stays && app.tries_a_front();
                    app.ends(f, stays);
                    fp::feel::haptic(if stays { "success" } else { "tick" });
                    draw = Draw::All;
                    if front {
                        turns.shows_the_front(app, f, fonts, &c, now);
                    }
                }
                Ask::Restart => {
                    if job::ask("restart", "") {
                        // (the system of another day comes with the icons of that day, and with whatever else was put on then)
                        for form in app.time.worn_at(&app.job.about).filter(|_| app.job.how == "back").unwrap_or_default() {
                            ships::wear(form, false, false, None);
                        }
                        app.job.state = State::Leaving;
                        live.left = Instant::now();
                        app.fit(f);
                    }
                }
                Ask::Mod(text) => {
                    if let Err(why) = fp::ask_agent(&text) {
                        println!("osstore: {why}");
                    }
                }
                Ask::Make(what) => {
                    let text = if what.is_empty() { "Make a change to my phone’s system: ".to_string() } else { format!("Make a change to my phone’s system: {what}") };
                    if let Err(why) = fp::ask_agent(&text) {
                        println!("osstore: {why}");
                    }
                }
                Ask::Violet => {
                    let _ = fp::request_open("agent");
                }
                Ask::Prepare(id) => {
                    let title = app.mine.iter().find(|m| m.id == id).map(|m| m.name.clone()).unwrap_or_default();
                    job::ask("prepare", &format!("\"id\":{},\"title\":{}", violet::agent::quote(&id), violet::agent::quote(&title)));
                    app.job = job::Job { state: State::Asked, how: "publish".into(), about: id, title, ..Default::default() };
                    app.open(f, Scr::Working);
                    turns.opens(app, f, fonts, &c, now);
                }
                Ask::Publish => {
                    publish(app);
                    app.fit(f);
                }
                Ask::Shoot(n) => {
                    if let Some((name, open)) = edit::PLACES.get(n) {
                        let q = violet::agent::quote;
                        let sent = job::ask("picture", &format!("\"id\":{},\"open\":{}", q(&app.job.about), q(open)));
                        app.edit.why = if sent { String::new() } else { "Violet’s Agent is not running. Open Violet and try again.".into() };
                        if sent {
                            app.edit.taking = Some(name.to_string());
                            app.job.state = State::Asked;
                        }
                        app.fit(f);
                    }
                }
                Ask::Refresh => {
                    app.loading = true;
                    app.error.clear();
                    live.net.list();
                    app.fit(f);
                }
                Ask::Glide(to) => {
                    app.fit(f);
                    let off = app.list_ref().offset();
                    // (a page that makes room for the keyboard goes with it)
                    glide = if app.scr() == Scr::Edit && app.edit.rides(off, to) { None } else { Some((off, to, now)) };
                }
            }
        }
    }
}

fn goes_through_time(app: &App) -> bool {
    (app.scr() == Scr::Time || app.time.through()) && app.time.moving()
}
/// When the phone one goes back to in Time Machine has filled the glass, what was on then is put on: that is the phone now, and Home shows it. True: it was just now.
fn is_now(app: &mut App, f: &Typography) -> bool {
    let Some(forms) = app.time.filled() else { return false };
    // (what was only tried is on for good if it was on then)
    if app.tried.as_ref().is_some_and(|t| forms.contains(&t.form)) {
        app.ends(f, true);
    }
    app.wear(f, &forms, false, false);
    app.time.is_now();
    fp::feel::haptic("success");
    if violet::sys("home") != "ok" {
        app.time.comes_out();
    }
    true
}

/// The marker's signs boil at ten frames a second; the light in Violet's ring goes round in thirty.
const BREATH: Duration = Duration::from_micros(33_333);
/// (while a caret goes or comes, sooner)
fn again(app: &App) -> Duration {
    let breath = if app.flies() { BREATH / 2 } else { BREATH };
    app.written().map_or(breath, |(field, ..)| field.wait().min(breath))
}

/// A number of this phone's own, made once: a rating from it counts once, and says nothing about who it is.
fn phone() -> String {
    const FILE: &str = "/data/osstore.phone";
    if let Ok(id) = std::fs::read_to_string(FILE) {
        if id.len() == 32 {
            return id;
        }
    }
    let mut raw = [0u8; 16];
    let _ = std::fs::File::open("/dev/urandom").and_then(|mut u| std::io::Read::read_exact(&mut u, &mut raw));
    let id: String = raw.iter().map(|b| format!("{b:02x}")).collect();
    let _ = std::fs::write(FILE, &id);
    id
}

/// A picture of the glass for whoever looks at it (tests).
#[cfg(test)]
fn shot(cv: &violet::Canvas, dir: &std::path::Path, name: &str) {
    let mut out = format!("P6 {} {} 255\n", cv.w, cv.h).into_bytes();
    out.extend(cv.px.iter().flat_map(|c| [(c >> 16) as u8, (c >> 8) as u8, *c as u8]));
    std::fs::write(dir.join(format!("{name}.ppm")), out).unwrap();
}

#[cfg(test)]
mod preview {
    //! Every page as a picture, to be looked at: OSSTORE_PREVIEW=DIR cargo test -p osstore preview
    //! (DIR/index.json and DIR/p/*.png as the store's service gives them; the pages go to DIR/out).
    use super::*;
    use crate::app::Hit;
    use crate::data::Kept;
    use crate::job::{Job, Mine, Shot};
    use crate::time::Moment;
    use violet::Canvas;
    use violet::faceplate::look::{hold_worn, settings_from, wear};

    /// The store as its service has it, and a phone of somebody who made something.
    fn world(dir: &str) -> App {
        let raw = std::fs::read_to_string(format!("{dir}/index.json")).unwrap();
        let mut index = Index::parse(&raw).unwrap();
        // (the file is from a service that rated: here as GitHub says it)
        index.github = true;
        for i in &mut index.items {
            i.stars = (i.installs / 4) as f32;
        }
        let mut app = App::new(index, Installed::default());
        for i in &app.index.items {
            app.abouts.insert(i.repo.clone(), crate::hub::About { installs: i.installs as u64, version: "1.2".into() });
        }
        app.people = board::first();
        app.me = "Leanderlorenzo".into();
        app.now = NOW + 3600;
        app.paired = true;
        app.still = true;
        app.loading = false;
        faces(&mut app);
        app
    }
    /// The pictures the page in front asks for, read once.
    fn pictures(app: &mut App, dir: &str, f: &Typography) {
        static READ: std::sync::Mutex<std::collections::BTreeMap<String, Vec<u32>>> = std::sync::Mutex::new(std::collections::BTreeMap::new());
        let page = app.page(f, app.scr());
        let mut want: Vec<String> = page.put.iter().filter_map(|p| if let app::El::Phone { pic, .. } = &p.el { Some(pic.clone()) } else { None }).collect();
        if app.scr() == Scr::Time {
            want.extend(app.time.moments().iter().flat_map(|m| [app.picture_of(m), app.home_of(m)]));
        }
        want.extend(app.full_picture());
        want.extend(app.wanted(&[]));
        for w in want {
            if w == "home" && app.pics.contains_key(&w) {
                continue;
            }
            // (Home as it came is the phone of the service's list there, not ours)
            if let Some(pic) = ships::picture(&w).filter(|_| w != "home") {
                app.pics.insert(w, pic);
                continue;
            }
            let file = if w == "home" { format!("{dir}/p/home.png") } else { format!("{dir}{w}") };
            // (one that is not in the folder stands there empty)
            let Ok(raw) = std::fs::read(file) else { continue };
            let px = READ.lock().unwrap().entry(w.clone()).or_insert_with(|| pics::png(&raw).unwrap()).clone();
            app.pics.insert(w, pics::Picture::of(px));
        }
    }
    fn save(cv: &Canvas, dir: &str, name: &str) {
        let mut out = format!("P6 {} {} 255\n", violet::W, violet::H).into_bytes();
        out.extend(cv.px.iter().flat_map(|c| [(c >> 16) as u8, (c >> 8) as u8, *c as u8]));
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(format!("{dir}/{name}.ppm"), out).unwrap();
    }

    fn scene(name: &str, dir: &str, f: &Typography, fonts: &Fonts, set: impl FnOnce(&mut App)) {
        let mut app = world(dir);
        set(&mut app);
        pictures(&mut app, dir, f);
        app.deepen(true);
        let mut cv = Canvas::new(violet::W, violet::H);
        app.draw(&mut cv, f, fonts);
        // (how long one frame of it takes: with --release, and CLOCK=1)
        if std::env::var_os("CLOCK").is_some() {
            let begin = Instant::now();
            (0..20).for_each(|_| app.draw(&mut cv, f, fonts));
            println!("{name}: {:.2} ms", begin.elapsed().as_secs_f64() * 50.0);
        }
        save(&cv, &format!("{dir}/out"), name);
    }

    const NOW: i64 = 1_798_070_000;

    fn at(app: &App, name: &str) -> u16 {
        app.index.items.iter().position(|i| i.name == name).unwrap_or_else(|| panic!("no {name}")) as u16
    }
    fn have(app: &mut App, names: &[&str]) {
        app.installed.changes = names
            .iter()
            .map(|n| {
                let i = app.item(at(app, n)).unwrap();
                Kept { at: i.at(), system: i.system, name: i.name.clone(), line: i.line.clone(), sign: i.sign.clone(), part: i.part.clone(), inside: String::new() }
            })
            .collect();
        // each day's list, the newest first: hours before now, and what was on the phone
        let m = |app: &App, hours: i64, names: &[&str]| Moment { at: NOW - hours * 3600, list: names.iter().map(|n| app.item(at(app, n)).unwrap()).map(|i| (i.at(), i.name.clone(), i.sign.clone())).collect() };
        let v = [
            (0, names.to_vec()),
            (3, vec!["Six large tiles", "Round keyboard", "Droplet volume"]),
            (7, vec!["Six large tiles", "Round keyboard"]),
            (19, vec!["Six large tiles"]),
            (22, vec!["Warm paper"]),
            (23, vec!["Night Phone"]),
            (120, vec!["Reading Phone"]),
            (260, vec![]),
        ];
        let v = v.iter().map(|(h, n)| m(app, *h, n)).collect();
        app.time.fill(v);
    }
    fn job(app: &mut App, name: &str, how: &str, state: State, pct: u8) {
        let i = app.item(at(app, name)).unwrap().clone();
        app.job = Job { id: "1".into(), state, how: how.into(), about: i.repo, title: i.name, pct, step: 2, message: "Building the apps".into(), ..Default::default() };
    }
    fn made(app: &mut App) {
        let shot = |n: usize, pic: &str| Shot { name: if n == 0 { "phone.png".into() } else { format!("phone-{}.png", n + 1) }, at: format!("/p/{pic}.png") };
        let m = |id: &str, name: &str, line: &str, pics: &[&str], days: i64, repo: &str| Mine {
            id: id.into(),
            name: name.into(),
            line: line.into(),
            text: "Snow falls behind your tiles, slowly. It rests when the phone does.".into(),
            category: "Fun".into(),
            sign: "flake".into(),
            when: NOW - days * 86_400,
            size: 240_000,
            here: "h".repeat(40),
            part: "other".into(),
            repo: repo.into(),
            picture: format!("/p/{}.png", pics[0]),
            shots: pics.iter().enumerate().map(|(n, p)| shot(n, p)).collect(),
            system: false,
        };
        app.mine = vec![m("snowfall", "Snowfall", "It snows on Home", &["snow", "home"], 0, ""), m("loupe", "Text loupe", "Words under your finger", &["edge"], 1, ""), m("eyes", "Eyes", "Tiles that look", &["eyes"], 3, "Leanderlorenzo/eyes"), m("paper", "Warm paper", "Cream pages", &["paper"], 6, "")];
        let p = app.mine[0].clone();
        app.sheet = edit::Sheet::of(&p);
        app.job = Job { id: "2".into(), state: State::Page, how: "publish".into(), about: "snowfall".into(), title: p.name.clone(), pct: 62, step: 2, page: Some(p), ..Default::default() };
    }
    /// The page that edits yours, a field open or none.
    fn editing(app: &mut App, f: &Typography, field: Option<u8>) {
        made(app);
        app.act(f, Hit::Edit);
        app.open(f, Scr::Edit);
        if let Some(n) = field {
            app.edit.open(Some(n));
        }
        rest(app);
    }
    /// Everything that moves comes to rest.
    fn rest(app: &mut App) {
        let mut t = violet::frame::time();
        for _ in 0..90 {
            t += Duration::from_millis(16);
            app.time.advance(t);
            app.edit.advance(t);
        }
    }

    /// What moves when an icon set is put on, taken off, or brought back, sixty frames a second: OSSTORE_FILM=DIR writes DIR/NAME-NN.ppm.
    #[test]
    fn films_of_the_icon_sets() {
        let Ok(dir) = std::env::var("OSSTORE_FILM") else { return };
        let _look = hold_worn();
        let (f, fonts) = (Typography::load(), Fonts::load());
        data::all_24();
        // (`moves`: what a finger does, or somebody else, at each frame)
        let film = |name: &str, set: &dyn Fn(&mut App), moves: &dyn Fn(&mut App, usize), frames: usize| {
            if std::env::var("ONLY").is_ok_and(|o| !o.split(',').any(|o| name.starts_with(o))) {
                return;
            }
            wear(settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio"), ("seam", "4"), ("iconTheme", "rough")]));
            fp::look::exchange(std::env::var_os("DARK").is_some());
            let mut app = App::new(Index { github: true, ..Index::default() }, Installed::default());
            app.bring(ships::items());
            (app.now, app.loading, app.people) = (NOW + 3600, false, board::first());
            faces(&mut app);
            app.pics.insert("home".into(), ships::picture("home").unwrap());
            let all: Vec<u16> = (0..app.index.items.len() as u16).collect();
            for name in app.wanted(&all).into_iter().chain(ships::items().into_iter().map(|i| i.picture)) {
                if let Some(pic) = ships::picture(&name) {
                    app.pics.insert(name, pic);
                }
            }
            app.time.learn(&Installed::default(), NOW - 100_000, NOW - 100_000);
            worn::parts().for_each(|(key, own)| worn::Form::of(key, own).unwrap().put_on());
            set(&mut app);
            app.since = Instant::now() - Duration::from_secs(5);
            // (what stands on the page has stood there for a second)
            let mut t = violet::frame::time() - Duration::from_secs(1);
            for _ in 0..58 {
                t += Duration::from_micros(16_667);
                app.flow(t);
            }
            let mut t = violet::frame::time();
            let mut cv = Canvas::new(violet::W, violet::H);
            for n in 0..frames {
                moves(&mut app, n);
                t += Duration::from_micros(16_667);
                app.flow(t);
                app.time.advance(t);
                app.fit(&f);
                app.draw(&mut cv, &f, &fonts);
                let mut out = format!("P6 {} {} 255\n", violet::W, violet::H).into_bytes();
                out.extend(cv.px.iter().flat_map(|c| [(c >> 16) as u8, (c >> 8) as u8, *c as u8]));
                std::fs::write(format!("{dir}/{name}-{n:02}.ppm"), out).unwrap();
            }
        };
        let page = |a: &mut App, n: &str| a.open(&f, Scr::Item(at(a, n)));
        let on = |a: &mut App, repo: &str| a.wear(&f, &[ships::form(repo).unwrap()], false, false);
        for (name, what) in [("put", "Loop"), ("slim", "Slim")] {
            film(name, &|a| page(a, what), &|a, n| {
                if n == 0 {
                    let Some(Ask::Wear(form, off)) = a.act(&f, Hit::Do) else { panic!() };
                    a.wear(&f, &[form], off, false);
                }
            }, 44);
        }
        // the line between yours and theirs, pushed to one side and thrown to the other; and Home takes back what was tried while its page is open
        for (name, to, let_go) in [("push", 70.0, 24), ("throw", 250.0, 9)] {
            film(name, &|a| page(a, "Slim"), &|a, n| {
                let x = 180.0 + (to - 180.0) * (n.min(let_go) as f32 / let_go as f32);
                let kind = if n == 0 { violet::device::TOUCH_DOWN } else if n < let_go { violet::device::TOUCH_MOVE } else { violet::device::TOUCH_UP };
                if n <= let_go {
                    a.touch(&f, kind, x, 400.0, 16_667 * n as u64);
                }
            }, 60);
        }
        film("gone", &|a| {
            on(a, "own.control/slim");
            page(a, "Slim");
        }, &|a, n| {
            if n == 0 {
                ships::form("own.control/hill").unwrap().put_on();
                a.worn(&f, NOW);
            }
        }, 60);
        film("off", &|a| {
            on(a, "icons/crayon");
            on(a, "own.control/slim");
            a.open(&f, Scr::Had);
        }, &|a, n| if n == 0 { a.wear(&f, &[ships::without("icons/crayon").unwrap()], true, false) }, 40);
        film("back", &|a| {
            on(a, "icons/loop");
            on(a, "icons/pebble");
            a.time.start(1);
            a.open(&f, Scr::Time);
        }, &|a, n| if n == 0 { on(a, "icons/loop") }, 50);
        wear(violet::faceplate::look::Settings::default());
    }

    /// What comes, sixty frames a second, drawn as the loop draws it: all of it when the Mac said something new, else only where something
    /// changed. OSSTORE_COMES=DIR (as OSSTORE_PREVIEW)
    /// writes every fourth frame as DIR/film/NAME-NNN.ppm.
    #[test]
    fn films_of_what_comes() {
        let Ok(dir) = std::env::var("OSSTORE_COMES") else { return };
        let _look = hold_worn();
        wear(settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio"), ("seam", "4")]));
        let (f, fonts) = (Typography::load(), Fonts::load());
        data::all_24();
        let film = |name: &str, frames: usize, set: &dyn Fn(&mut App), each: &dyn Fn(usize, &mut App)| {
            let mut app = world(&dir);
            app.still = false;
            set(&mut app);
            pictures(&mut app, &dir, &f);
            app.deepen(true);
            app.since = Instant::now() - Duration::from_secs(5);
            app.fit(&f);
            let mut cv = Canvas::new(violet::W, violet::H);
            app.draw(&mut cv, &f, &fonts);
            let (mut t, mut was) = (violet::frame::time(), Vec::new());
            for n in 0..frames {
                t += Duration::from_micros(16_667);
                let said = app.job.clone();
                each(n, &mut app);
                app.flow(t);
                app.time.advance(t);
                let now = app.rooms(&f).expect("no question is up");
                for part in now.iter().chain(&was).chain((app.job != said).then_some(&violet::Rect::new(0, 0, violet::W as i32, violet::H as i32))) {
                    cv.set_clip(*part);
                    app.draw(&mut cv, &f, &fonts);
                }
                cv.reset_clip();
                was = now;
                if n % 4 == 0 {
                    save(&cv, &format!("{dir}/film"), &format!("{name}-{n:03}"));
                }
            }
        };
        // the Mac says how far it is in steps, asks once whether it may, and then it is there
        let goes = |n: usize| match n { 0..32 => (State::Asked, 0), 32..344 => (State::Working, ((n - 32) / 24 * 100 / 13) as u8), 344..420 => (State::Allow, 100), _ => (State::Restart, 100) };
        film("install", 500, &|a| a.open(&f, Scr::Item(at(a, "Droplet volume"))), &|n, a| {
            if n >= 8 {
                let (state, pct) = goes(n - 8);
                job(a, "Droplet volume", "install", state, pct);
            }
        });
        film("rows", 130, &|_| {}, &|n, a| {
            let (state, pct) = goes(n + 32);
            let new = a.of_kind(front::Kind::All)[1].name.clone();
            job(a, &new, "install", state, pct);
        });
        film("back", 500, &|a| {
            have(a, &["Six large tiles", "Round keyboard", "Droplet volume", "Full-screen clock"]);
            a.time.start(2);
            a.open(&f, Scr::Time);
        }, &|n, a| {
            if n >= 8 {
                let (state, pct) = goes(n - 8);
                let about = a.time.moments()[2].at.to_string();
                a.job = Job { id: "1".into(), state, how: "back".into(), about, title: "Yesterday".into(), pct, ..Default::default() };
            }
        });
        film("adding", 240, &|a| {
            made(a);
            a.open(&f, Scr::Page);
        }, &|n, a| {
            if n >= 8 {
                (a.job.state, a.job.pct) = (State::Working, ((n - 8) / 24 * 9) as u8);
            }
        });
        wear(violet::faceplate::look::Settings::default());
    }

    #[test]
    fn preview() {
        let Ok(dir) = std::env::var("OSSTORE_PREVIEW") else { return };
        let _look = hold_worn();
        wear(settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio"), ("seam", "4")]));
        fp::look::exchange(std::env::var_os("DARK").is_some());
        // (IVORY=1: in ivory pages)
        if std::env::var_os("IVORY").is_some() {
            fp::look::by_day();
            wear(settings_from(&[fp::look::PHONE_BASE, &[("theme", "ivory"), ("ground", "100"), ("box", "0")]].concat()));
        }
        let (f, fonts) = (Typography::load(), Fonts::load());
        // (HALF=1: twice twelve hours)
        if std::env::var_os("HALF").is_none() {
            data::all_24();
        }
        let only = std::env::var("ONLY").unwrap_or_default();
        let go = |name: &str, set: &dyn Fn(&mut App)| {
            if only.is_empty() || only.split(',').any(|o| name.starts_with(o)) {
                scene(name, &dir, &f, &fonts, |a| set(a));
            }
        };
        let foot = |a: &mut App| {
            let end = a.page(&f, a.scr()).max();
            a.fit(&f);
            a.list().set(end);
        };
        go("01-store", &|_| {});
        go("01-store-mid", &|a| a.front.list().set(380.0));
        go("01b-store-foot", &foot);
        go("01c-only-yours", &|a| {
            made(a);
            a.job = Job::default();
            a.index = Index::default();
            let mine = std::mem::take(&mut a.mine);
            a.made(mine);
        });
        go("01d-yours-page", &|a| {
            made(a);
            a.job = Job::default();
            let mine = std::mem::take(&mut a.mine);
            a.made(mine);
            a.open(&f, Scr::Item(at(a, "Text loupe")));
        });
        go("01e-loading", &|a| {
            a.index = Index::default();
            a.loading = true;
        });
        let kind = |a: &mut App, n: usize| {
            a.fit(&f);
            a.front.strip.put(n);
            a.fit(&f);
            a.front.settle();
            a.goes_on(&f, Instant::now());
            a.front.settle();
        };
        go("03-looks", &|a| kind(a, 1));
        go("05-animations", &|a| kind(a, 2));
        go("06-bar", &|a| {
            kind(a, 1);
            a.act(&f, Hit::Kinds);
            a.goes_on(&f, Instant::now());
            a.front.settle();
        });
        let drops = |a: &App| at(a, "Droplet volume");
        go("11-change", &|a| a.open(&f, Scr::Item(drops(a))));
        go("11b-starred", &|a| {
            a.open(&f, Scr::Item(drops(a)));
            a.act(&f, Hit::Star);
            std::thread::sleep(Duration::from_millis(500));
        });
        // what comes with the phone, and the page of each
        let shelf = |a: &mut App| {
            a.index = Index { github: true, ..Index::default() };
            a.bring(ships::items());
            a.pics.insert("home".into(), ships::picture("home").unwrap());
        };
        go("10-shelf", &|a| shelf(a));
        go("10b-shelf-looks", &|a| {
            shelf(a);
            kind(a, 1);
        });
        for item in ships::items() {
            let name = item.repo.replace('/', "-");
            go(&format!("ship-{name}"), &|a| {
                shelf(a);
                a.open(&f, Scr::Item(at(a, &item.name)));
            });
            // (and as it fills the screen at a touch)
            go(&format!("full-{name}"), &|a| {
                shelf(a);
                a.open(&f, Scr::Item(at(a, &item.name)));
                a.open(&f, Scr::Full);
            });
        }
        go("12-forks", &|a| {
            a.open(&f, Scr::Item(drops(a)));
            a.list().set(560.0);
        });
        go("12b-foot", &|a| {
            a.open(&f, Scr::Item(drops(a)));
            foot(a);
        });
        go("13-installing", &|a| {
            job(a, "Droplet volume", "install", State::Working, 58);
            a.open(&f, Scr::Item(drops(a)));
        });
        go("13b-open", &|a| {
            job(a, "Droplet volume", "install", State::Working, 100);
            a.open(&f, Scr::Item(drops(a)));
        });
        go("15-restart", &|a| {
            job(a, "Droplet volume", "install", State::Restart, 100);
            a.open(&f, Scr::Item(drops(a)));
        });
        go("16-failed", &|a| {
            have(a, &["Round keyboard"]);
            job(a, "Droplet volume", "install", State::Failed, 20);
            a.job.message = "Droplet volume and Round keyboard change the same place in Violet. Only one of them fits.".into();
            a.job.conflict = vec!["Round keyboard".into(), "Droplet volume".into()];
            a.open(&f, Scr::Item(drops(a)));
        });
        go("16b-update", &|a| {
            have(a, &["Droplet volume"]);
            a.installed.changes[0].at.commit = "0".repeat(40);
            a.open(&f, Scr::Item(drops(a)));
        });
        go("17-had", &|a| {
            have(a, &["Full-screen clock", "Round keyboard", "Droplet volume"]);
            a.open(&f, Scr::Time);
            a.open(&f, Scr::Had);
        });
        go("17b-works", &|a| {
            have(a, &["Full-screen clock", "Round keyboard"]);
            job(a, "Droplet volume", "install", State::Working, 38);
        });
        go("17f-restart", &|a| {
            have(a, &["Full-screen clock", "Round keyboard"]);
            job(a, "Droplet volume", "install", State::Restart, 100);
        });
        go("17g-newer", &|a| {
            have(a, &["Full-screen clock", "Round keyboard", "Droplet volume"]);
            for c in &mut a.installed.changes {
                c.at.commit = "0".repeat(40);
            }
        });
        go("17c-nothing", &|a| a.open(&f, Scr::Had));
        go("17e-new-violet", &|a| {
            have(a, &["Night Phone", "Round keyboard"]);
            a.installed = Installed::default();
            a.time.learn(&Installed::default(), NOW + 1000, NOW + 1000);
            a.stands(Scr::Main);
        });
        go("17d-on", &|a| {
            have(a, &["Droplet volume"]);
            a.open(&f, Scr::Item(drops(a)));
        });
        go("19-system", &|a| a.open(&f, Scr::Item(at(a, "Night Phone"))));
        go("20-parts", &|a| {
            a.open(&f, Scr::Item(at(a, "Night Phone")));
            a.list().set(500.0);
        });
        go("25-add", &|a| {
            made(a);
            a.open(&f, Scr::Add);
        });
        go("25b-add-foot", &|a| {
            made(a);
            a.open(&f, Scr::Add);
            foot(a);
        });
        go("25c-add-none", &|a| a.open(&f, Scr::Add));
        for (name, how, about) in [("25d-add-preparing", "publish", "snowfall"), ("25e-add-installing", "install", "made/snowfall")] {
            go(name, &|a| {
                made(a);
                a.job = Job { id: "1".into(), state: State::Working, how: how.into(), about: about.into(), pct: 45, ..Default::default() };
                a.open(&f, Scr::Add);
            });
        }
        go("27-ready", &|a| {
            made(a);
            a.job.state = State::Working;
            a.open(&f, Scr::Working);
        });
        go("28-page", &|a| {
            made(a);
            a.open(&f, Scr::Page);
        });
        go("28a-one", &|a| {
            made(a);
            a.sheet.shots.truncate(1);
            a.open(&f, Scr::Page);
        });
        go("28c-turning", &|a| {
            made(a);
            a.open(&f, Scr::Page);
            a.turn.set(0.4);
        });
        go("28b-long", &|a| {
            made(a);
            a.sheet.text = "Snow falls behind your tiles, slowly. It rests when the phone does, and it comes back when you look. ".repeat(4).trim().into();
            a.open(&f, Scr::Page);
        });
        go("29-edit", &|a| editing(a, &f, None));
        go("29a-name", &|a| editing(a, &f, Some(edit::NAME)));
        go("29b-category", &|a| editing(a, &f, Some(edit::KIND)));
        go("29c-text", &|a| {
            editing(a, &f, Some(edit::TEXT));
            let to = a.edit.reach(&f, 0.0);
            a.list().set(to);
        });
        go("29d-taking", &|a| {
            editing(a, &f, None);
            a.edit.sheet.shots.truncate(1);
            a.edit.taking = Some("Music".into());
        });
        go("29e-which", &|a| {
            editing(a, &f, None);
            a.edit.ask.to(1.0, 0.0);
            rest(a);
        });
        go("30-in", &|a| {
            made(a);
            a.job.state = State::Published;
            a.open(&f, Scr::Page);
        });
        let machine = |a: &mut App, n: usize| {
            have(a, &["Six large tiles", "Round keyboard", "Droplet volume", "Full-screen clock"]);
            a.time.start(n);
            a.open(&f, Scr::Time);
        };
        go("31-time", &|a| machine(a, 2));
        go("31b-now", &|a| machine(a, 0));
        go("31c-between", &|a| {
            machine(a, 2);
            // a finger half a stop further on the wheel
            a.time.touch(TOUCH_DOWN, 180.0, 612.0, 1);
            a.time.touch(TOUCH_MOVE, 180.0, 612.0 - 22.5, 9);
        });
        go("31d-oldest", &|a| machine(a, 7));
        go("35-ask", &|a| {
            machine(a, 4);
            a.act(&f, Hit::Go);
            rest(a);
        });
        // what comes with the phone (ships.rs), and what Time Machine makes of it
        let sets = |a: &mut App, on: &[&str]| {
            a.index = Index { github: true, ..Index::default() };
            a.bring(ships::items());
            a.pics.insert("home".into(), ships::picture("home").unwrap());
            // (each put on after the other, "" takes the icons off; what is on in the end is on this phone, so yours is what it has)
            worn::parts().for_each(|(key, own)| worn::Form::of(key, own).unwrap().put_on());
            let mut has: Vec<data::Item> = Vec::new();
            let m = |at: i64, has: &[data::Item]| Moment { at, list: has.iter().map(|i| (i.at(), i.name.clone(), i.sign.clone())).collect() };
            let mut all = vec![m(NOW - 40 * 3600, &has)];
            for (i, n) in on.iter().enumerate() {
                let new = (!n.is_empty()).then(|| a.item(at_(a, n)).unwrap().clone());
                let part = new.as_ref().map_or("iconTheme".to_string(), |n| n.part.clone());
                ships::form(&new.as_ref().map_or(String::new(), |n| n.repo.clone())).or_else(|| ships::without("icons/loop")).unwrap().put_on();
                has.retain(|h| h.part != part);
                has.extend(new);
                all.insert(0, m(NOW - 600 * (on.len() - i) as i64, &has));
            }
            a.installed = Installed::read(None);
            a.time.fill(all);
            a.installed.in_order(|repo| a.time.since(repo));
        };
        fn at_(a: &App, n: &str) -> u16 {
            at(a, n)
        }
        go("60-sets-store", &|a| sets(a, &[]));
        go("60b-sets-loading", &|a| {
            sets(a, &[]);
            a.loading = true;
        });
        go("60c-sets-no-network", &|a| {
            sets(a, &[]);
            a.error = "No connection.".into();
        });
        go("61-sets-looks", &|a| {
            sets(a, &["Loop"]);
            kind(a, 1);
        });
        for name in ["Loop", "Crayon", "Pebble", "Thread"] {
            go(&format!("62-{}", name.to_lowercase()), &|a| {
                sets(a, &[]);
                a.open(&f, Scr::Item(at(a, name)));
            });
        }
        go("62b-loop-foot", &|a| {
            sets(a, &[]);
            a.open(&f, Scr::Item(at(a, "Loop")));
            foot(a);
        });
        go("60d-store-mid", &|a| {
            sets(a, &[]);
            a.front.list().set(434.0);
        });
        go("60e-store-foot", &|a| {
            sets(a, &[]);
            foot(a);
        });
        for (name, what, at) in [("70-hill", "Hill", None), ("71-slim", "Slim", None), ("71b-slim-left", "Slim", Some(-4.0)), ("71c-slim-right", "Slim", Some(217.0)), ("71d-slim-near", "Slim", Some(34.0)), ("72-thumb", "At your thumb", None), ("73-smoke", "Smoke", None), ("73b-smoke-right", "Smoke", Some(196.0)), ("74c-volume", "Volume card", None), ("74d-volume-half", "Volume card", Some(102.0))] {
            // (one that this phone has no setting for is not in the store: ships.rs)
            if !ships::items().iter().any(|i| i.name == what) {
                continue;
            }
            go(name, &|a| {
                sets(a, &[]);
                a.open(&f, Scr::Item(at_(a, what)));
                if let Some(x) = at {
                    a.line_at(x);
                }
            });
        }
        go("71e-slim-tried", &|a| {
            sets(a, &[]);
            a.tried = Some(worn::Tried { form: ships::form("own.control/slim").unwrap(), before: ships::form("own.control/hill").unwrap(), name: "Slim".into(), sign: "pill".into() });
            a.open(&f, Scr::Item(at_(a, "Slim")));
        });
        go("73c-smoke-on", &|a| {
            sets(a, &["Smoke"]);
            a.open(&f, Scr::Item(at_(a, "Smoke")));
        });
        go("71f-slim-on", &|a| {
            sets(a, &["Slim"]);
            a.open(&f, Scr::Item(at_(a, "Slim")));
        });
        go("71g-hill-off", &|a| {
            sets(a, &["Slim"]);
            a.open(&f, Scr::Item(at_(a, "Hill")));
        });
        // the phone touched on the side of theirs, and of yours
        for (name, x) in [("71h-full", 250.0), ("71i-full-yours", 90.0)] {
            go(name, &|a| {
                sets(a, &[]);
                a.open(&f, Scr::Item(at_(a, "Slim")));
                a.touch(&f, violet::device::TOUCH_DOWN, x, 300.0, 1_000);
                a.touch(&f, violet::device::TOUCH_UP, x, 300.0, 40_000);
                a.open(&f, Scr::Full);
            });
        }
        go("74-looks", &|a| {
            sets(a, &["Slim"]);
            kind(a, 1);
        });
        go("75-installed", &|a| {
            sets(a, &["Loop", "Slim"]);
            a.open(&f, Scr::Had);
        });
        go("76-paper", &|a| {
            a.index.items.iter_mut().filter(|i| i.name == "Warm paper").for_each(|i| i.part = "look".into());
            let n = at_(a, "Warm paper");
            a.open(&f, Scr::Item(n));
        });
        go("63-crayon-on", &|a| {
            sets(a, &["Loop", "Crayon"]);
            a.open(&f, Scr::Item(at(a, "Crayon")));
        });
        go("64-sets-installed", &|a| {
            sets(a, &["Loop", "Crayon"]);
            a.open(&f, Scr::Had);
        });
        let machine = |a: &mut App, n: usize| {
            sets(a, &["Loop", "Crayon", "Pebble", "Thread"]);
            a.time.start(n);
            a.open(&f, Scr::Time);
        };
        go("65-time-now", &|a| machine(a, 0));
        go("65b-time-pebble", &|a| machine(a, 1));
        go("65c-time-before", &|a| machine(a, 4));
        go("66-time-ask", &|a| {
            machine(a, 3);
            a.act(&f, Hit::Go);
            rest(a);
        });
        go("67-sets-person", &|a| {
            sets(a, &[]);
            a.open(&f, Scr::Item(at(a, "Loop")));
            a.open(&f, Scr::Person(at(a, "Loop")));
        });
        let looks_for = |a: &mut App, what: &str| {
            sets(a, &[]);
            a.fit(&f);
            a.act(&f, Hit::Search);
            what.chars().for_each(|c| a.typed_key(&f, Key::Typed(c)));
            a.front.find.keyboard.stand();
            a.goes_on(&f, Instant::now());
            a.front.settle();
        };
        go("46-search", &|a| looks_for(a, "lo"));
        go("46b-search-empty", &|a| looks_for(a, ""));
        go("47-nobody", &|a| looks_for(a, "zebra"));
        go("48-board", &|a| a.open(&f, Scr::Board));
        go("49-person", &|a| {
            a.open(&f, Scr::Board);
            a.open(&f, Scr::Person(a.people.iter().position(|p| p.name == "Leanderlorenzo").unwrap_or(0) as u16));
        });
        go("50-full", &|a| {
            a.open(&f, Scr::Item(drops(a)));
            a.open(&f, Scr::Full);
        });
    }
}
