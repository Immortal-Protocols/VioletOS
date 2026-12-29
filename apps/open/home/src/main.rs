//! Home: installed applications, search, and the voice agent on the Faceplate tile grid.
mod app_remove;
mod beside;
mod bento;
mod bins;
mod black;
mod board;
mod build;
mod changed;
mod dress;
#[cfg(test)]
mod carrysim;
mod clock;
mod edit;
mod games;
mod hand;
mod hold;
mod key;
mod land;
mod mac_offer;
#[path = "../../notes/src/note_search.rs"]
mod note_search;
#[cfg(test)]
mod alone;
#[cfg(test)]
mod phone;
mod piece;
mod press;
mod pull;
mod rename;
mod search;
mod since;
mod sits;
mod stage;
mod tile;
mod trail;
mod ui;
mod update_card;
mod whats_new;

use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use clock::Glance;
use violet::shop::meter;
use violet::{
    device::{MT_DOWN, MT_MOVE, MT_UP, TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP},
    Canvas, Fonts, Rect, Screen,
};

struct Drag {
    /// What it came down on, if the tiles have moved a little under it since: that is at rest again (`gives_up`), and a tap all the same if the finger goes no further.
    tap: Option<usize>,
    start_x: i32,
    start_y: i32,
    began: Instant,
    tile: Option<usize>,
    start_scroll: f32,
    search_pull: Option<f32>,
    search_pull_blocked: bool,
    /// in search: the field and what was found stretched by this finger (`search_pull` set)
    stretch: bool,
    /// the finger's samples by the touch's own time, for the speed it lets go with
    trail: trail::Trail,
    moved: bool,
}

/// Home is pulled down past its top, by a finger that came from row `from`: what hangs from the phone's top edge comes down
/// under it, and has the finger from here on (the owner, 25 December: "we need to get rid of the swiping down to enter the
/// search bar"). False: a phone without that edge, where a pull is search's as it always was.
fn edge_takes(from: i32) -> bool {
    let a = violet::sys(&format!("top pull {from}"));
    if !a.starts_with("ok") {
        println!("home: pulled down from {from}: {a}");
    }
    a.starts_with("ok") || a.starts_with("error soon") || a.starts_with("error no finger")
}

/// The touch's own time of an event (µs), as the Scroller reads it.
fn stamp(e: &violet::Event) -> u64 {
    violet::faceplate::scroll::stamp(e.t_us, Instant::now())
}

/// The size of the first tile (device px), for the canvases Home wants ahead.
fn tile_size(home: &bento::Home) -> (usize, usize) {
    home.tile_rect(0).map_or((332, 332), |r| (r.width().max(1) as usize, r.height().max(1) as usize))
}

/// The phone's top edge says Done while the tiles can be moved, or the foot does.
fn done_at_the_edge() -> bool {
    violet::faceplate::studio::on() && the_edge_speaks()
}

/// The sheet that asks for the name of `name`, over Home as it stands in `c` (rename.rs).
fn names(name: &str, s: &ui::State, c: &Canvas, stage: &mut stage::Stage, now: Instant) -> rename::Rename {
    let title = s.apps.iter().find(|a| a.name == name).map(|a| ui::display_label(a).to_string()).unwrap_or_default();
    let shown = edit::renamed(name).unwrap_or_else(|| title.clone());
    let mut under = stage.screen();
    under.copy_rows(c, 0, c.h as i32);
    rename::Rename::open(name, &title, &shown, under, now)
}

/// Its tiles can be moved no more: Home at rest is their last picture, and what stands over that at its foot. (Home drawn whole took 50 ms on the phone.)
fn leaves_edit(c: &mut Canvas, home: &mut bento::Home, s: &ui::State, fonts: &Fonts, board: &mut board::Board) {
    unblur(c);
    let was = home.scroll;
    home.editing = false;
    home.foot_room = bento::FOOT_ROOM;
    home.arrange_for(&s.apps, s);
    let all = c.bounds();
    if home.scroll != was {
        home.draw(c, fonts, s, all);
    } else {
        board.draw(c, home, s, fonts);
        if s.setup_shown() || home.key_stands(s) {
            home.draw(c, fonts, s, setup_rows(c).union(key::area()).intersect(all));
        }
    }
    mark_layout_drawn(home, s);
}

/// Every app that is installed, as the phone writes it down.
fn catalogue() -> String {
    #[cfg(test)]
    if let Some(all) = phone::catalogue() {
        return all;
    }
    std::fs::read_to_string("/apps/.home").unwrap_or_default()
}

/// The rows of Home's first-run foot, from the top of its fade to the screen's foot.
fn setup_rows(c: &Canvas) -> Rect {
    let card = bento::Home::setup_card_rect();
    let over = if violet::faceplate::studio::on() { 0 } else { violet::faceplate::px(bento::Home::SETUP_FADE) };
    Rect::new(0, (card.y0 - over).max(0), c.w as i32, c.h as i32)
}

use violet::CITIES;

/// How often a tile that moves with a sound reads its application's level: thirty a second.
const SOUND_PERIOD: Duration = Duration::from_millis(33);
/// How often Home asks for the handset's status (the charge, the wifi, what runs, the minute).
const STATUS_PERIOD: Duration = Duration::from_secs(2);

/// How often Home asks for the agent's state: quickly while it is active.
fn agent_period(s: &ui::State) -> Duration {
    Duration::from_millis(if s.agent.active() { 120 } else { 500 })
}

/// Return a finished or replaced `Press`'s pooled tile canvas to `stage`.
fn drop_press(press: &mut Option<press::Press>, stage: &mut stage::Stage) {
    if let Some(p) = press.take() {
        stage.keep(p.into_canvas());
    }
}

/// Return a finished or replaced `Landing`'s pooled tile canvas to `stage`.
fn drop_landing(landing: &mut Option<land::Landing>, stage: &mut stage::Stage) {
    if let Some(l) = landing.take() {
        stage.keep(l.into_canvas());
    }
}

/// The pictures of Home while nobody draws them (a finger or a throw moves the tiles, a window is on its way, search stands there): their time goes on. A sign that was drawing itself then stood there half drawn for good, or cut
/// in two where the tiles had come into view, because at rest its film had long been over and nothing changed any more. So who missed something is drawn once more when all is at rest, a few in each picture: all of them at
/// once would hold a finger that comes down just then.
#[derive(Default)]
struct Missed {
    some: bool,
    who: std::collections::HashSet<String>,
    now: usize,
}
impl Missed {
    /// So many in one picture.
    const AT_ONCE: usize = 3;
    /// It is now, and nothing was drawn since it was last asked.
    fn passes(&mut self, home: &mut bento::Home, s: &ui::State, boot_at: Instant) {
        let before = std::mem::replace(&mut home.motion_ms, boot_at.elapsed().as_secs_f64() * 1000.0);
        self.some = self.some || (0..s.apps.len()).any(|i| home.changed_picture(s, i, before).is_some());
    }
    fn any(&self) -> bool {
        self.some || !self.who.is_empty()
    }
    /// The pictures are drawn again.
    fn begins(&mut self, home: &bento::Home, s: &ui::State) {
        self.now = Self::AT_ONCE;
        let seen = |i: &usize| home.film_area(*i, bento::picture(&s.apps[*i].name)).is_some();
        if std::mem::take(&mut self.some) {
            self.who = (0..s.apps.len()).filter(seen).map(|i| s.apps[i].name.clone()).collect();
        } else if !self.who.is_empty() {
            // (one that is gone meanwhile is waited for no more)
            self.who.retain(|n| s.apps.iter().position(|a| a.name == *n).is_some_and(|i| seen(&i)));
        }
    }
    /// Whether that of `app` is one of those to be drawn once more now.
    fn next(&mut self, app: &str) -> bool {
        let is = self.now > 0 && self.who.remove(app);
        self.now -= is as usize;
        is
    }
}

/// What of Home may be on its way by itself while the tiles stand, and the canvases for it.
/// The third: a tile or a card that a finger has let go of, and that still stands pressed on the glass.
type Moves<'a> = (&'a mut Option<press::Press>, &'a mut Option<land::Landing>, &'a mut Option<usize>, &'a mut stage::Stage);

/// The tiles are about to move under a finger that may have come down on one of them (`now`): what moves is not pressed any more. A drag is one only after ten points, the tiles go along with the finger from the first: they were moved as they
/// were, the one under it pressed, and that is how it stood there then for good.
fn gives_up(now: bool, s: &mut ui::State, drag: &mut Drag, given_up: &mut Option<usize>) {
    let with_them = |i: &mut usize| *i < ui::FIXED || matches!(*i, ui::UPDATE | ui::MAC_OFFER | ui::MAC_OFFER_DISMISS | ui::BUILD);
    if let Some(i) = if now { s.pressed.take_if(with_them) } else { None } {
        (drag.tap, *given_up) = (Some(i), Some(i));
    }
}

/// The tiles that are not at rest are whole at once, as Home draws them where they stand now: the tiles are about to be moved as they are on the glass, or become a picture (a pull's), and what a tile had of its press went along
/// and stayed there, with the rest of it drawn at rest beyond a hard line. (28 December, the owner: "some widgets glitch and have edges".) What was drawn.
fn all_at_rest(c: &mut Canvas, home: &bento::Home, s: &ui::State, fonts: &Fonts, (press, landing, given_up, stage): Moves) -> Rect {
    let who = |name: &str| s.apps.iter().position(|a| a.name == name);
    let these = [press.as_ref().and_then(|p| who(&p.name)), landing.as_ref().and_then(|l| who(&l.name)), given_up.take()];
    drop_press(press, stage);
    drop_landing(landing, stage);
    let mut drawn = NOTHING;
    for r in these.into_iter().flatten().filter_map(|i| home.tile_rect(i)) {
        home.draw(c, fonts, s, r);
        drawn = drawn.union(r.intersect(c.bounds()));
    }
    drawn
}

/// Background sound-level poller state: sleeps with 0 CPU when inactive or no audio app runs.
struct SoundWatch {
    active: bool,
    apps: Vec<String>,
}

type SoundSample = (Instant, Vec<(String, Option<f32>)>);

/// Spawn the background sound-level poller so `violet::faceplate::sound_of()` never blocks the UI thread.
fn spawn_sound_poller() -> (Arc<(Mutex<SoundWatch>, Condvar)>, Arc<Mutex<Option<SoundSample>>>) {
    let watch = Arc::new((Mutex::new(SoundWatch { active: false, apps: Vec::new() }), Condvar::new()));
    let latest = Arc::new(Mutex::new(None::<SoundSample>));
    let w_bg = Arc::clone(&watch);
    let l_bg = Arc::clone(&latest);
    let _ = std::thread::Builder::new().name("home-sound-poll".into()).spawn(move || {
        let (lock, cvar) = &*w_bg;
        loop {
            let apps = {
                let mut guard = match lock.lock() {
                    Ok(g) => g,
                    Err(e) => e.into_inner(),
                };
                while !guard.active || guard.apps.is_empty() {
                    guard = match cvar.wait(guard) {
                        Ok(g) => g,
                        Err(e) => e.into_inner(),
                    };
                }
                guard.apps.clone()
            };
            let levels: Vec<(String, Option<f32>)> = apps
                .into_iter()
                .map(|name| {
                    let level = violet::faceplate::sound_of(&name);
                    (name, level)
                })
                .collect();
            if let Ok(mut slot) = l_bg.lock() {
                *slot = Some((Instant::now(), levels));
            }
            let guard = match lock.lock() {
                Ok(g) => g,
                Err(e) => e.into_inner(),
            };
            if guard.active && !guard.apps.is_empty() {
                let _ = cvar.wait_timeout(guard, SOUND_PERIOD);
            }
        }
    });
    (watch, latest)
}

/// Update the background sound poller's active flag and watched audio apps (only notifies on change).
fn sync_sound_watch(watch: &Arc<(Mutex<SoundWatch>, Condvar)>, active: bool, apps: &[ui::App], running: &std::collections::HashSet<String>) {
    let (lock, cvar) = &**watch;
    let Ok(mut guard) = lock.try_lock() else { return };
    let want: Vec<String> = if active {
        apps.iter()
            .filter(|a| tells(&a.name) && running.contains(&a.path()))
            .map(|a| a.name.clone())
            .collect()
    } else {
        Vec::new()
    };
    if guard.active != active || guard.apps != want {
        guard.active = active;
        guard.apps = want;
        cvar.notify_one();
    }
}

/// Only these applications' pictures move with a sound: Music (Locomo) and the Recorder.
fn tells(name: &str) -> bool {
    ["music", "recorder", "locomo"].iter().any(|n| name.eq_ignore_ascii_case(n))
}

/// Home's edge under the time (faceplate/edges.rs; the owner, 27 December: "on the home screen's top edge, icons shimmering
/// weirdly through"): what scrolls up goes softly out of sight there. Home draws into the screen's own surface and moves what
/// is on it, so the sharp rows under the edge are kept here. It is laid anew only when what lies under it has changed.
#[derive(Default)]
struct Edge {
    /// The sharp rows under it.
    clean: Vec<u32>,
    /// The rows of the surface that hold it now (0: none), and how far Home had scrolled then.
    rows: usize,
    drawn: f32,
}
/// So many rows of the panel it lies on.
const UNDER: usize = (violet::faceplate::edges::TIME_LOW * violet::faceplate::SCALE) as usize;

/// What the trash keeps lies over the foot of Home at rest (bins.rs) in the same way: the sharp rows under it, from which row on it lies, and what it looked like then.
#[derive(Default)]
struct Foot {
    clean: Vec<u32>,
    from: Option<usize>,
    drawn: u64,
}
/// The first row of the glass it ever takes.
const FOOT_TOP: usize = bins::TOP as usize;

thread_local! {
    static EDGE: std::cell::RefCell<Edge> = std::cell::RefCell::default();
    static FOOT: std::cell::RefCell<Foot> = std::cell::RefCell::default();
}

/// How far Home has scrolled under the time; none at rest, and in search, whose field stands there.
fn edge_scroll(home: &bento::Home) -> Option<f32> {
    (home.scroll > 0.0 && !home.searching).then_some(home.scroll)
}

/// The sharp rows back on the screen's surface, before anything reads or moves them.
fn unblur(c: &mut Canvas) {
    EDGE.with(|e| {
        let mut e = e.borrow_mut();
        if e.rows > 0 {
            let n = e.rows * c.w;
            violet::canvas::copy_u32(&mut c.px[..n], &e.clean[..n]);
            e.rows = 0;
        }
    });
    unfoot(c);
}
fn unfoot(c: &mut Canvas) {
    FOOT.with(|f| {
        let mut f = f.borrow_mut();
        if let Some(from) = f.from.take() {
            let at = from * c.w;
            violet::canvas::copy_u32(&mut c.px[at..], &f.clean[(from - FOOT_TOP) * c.w..]);
        }
    });
}

/// Restores sharp top-edge rows if a partial redraw rect `r` intersects the top edge,
/// so bounding-box unions (`dirty = dirty.union(r)`) can never bake its pixels into `EDGE.clean`.
fn unblur_if_touched(c: &mut Canvas, r: Rect) {
    let touched = EDGE.with(|e| {
        let rows = e.borrow().rows as i32;
        rows > 0 && r.y0 < rows && r.y1 > 0
    });
    if touched {
        unblur(c);
    }
    if FOOT.with(|f| f.borrow().from.is_some_and(|from| r.y1 > from as i32)) {
        unfoot(c);
    }
}

/// A pull begun on what the screen shows now, sharp: the edge is taken off first, so its
/// rows never become the pull's picture.
fn begin_pull(c: &mut Canvas, home: &mut bento::Home, s: &ui::State, fonts: &Fonts) -> pull::Pull {
    unblur(c);
    if !home.searching {
        home.notes = search::NoteIndex::load(&s.apps);
    }
    pull::Pull::begin(home, s, fonts, c)
}

/// Search, which stood, is about to move as a picture: what is taken of its words is let go of first.
fn words_go(pull: &Option<pull::Pull>, c: &mut Canvas, home: &bento::Home, s: &ui::State, fonts: &Fonts) {
    if pull.is_none() && home.searching && home.field.goes(&home.query) {
        let all = c.bounds();
        home.draw(c, fonts, s, all);
    }
}

/// Search closes by a touch (beside the results, the bottom edge, a result chosen): on the
/// one movement, from where it is (a stretch on its way back too). What was typed is cleared
/// once the pull has taken search as it stands.
fn close_search(pull: &mut Option<pull::Pull>, c: &mut Canvas, home: &mut bento::Home, s: &ui::State, fonts: &Fonts) {
    words_go(pull, c, home, s, fonts);
    let p = pull.get_or_insert_with(|| begin_pull(c, home, s, fonts));
    p.ready_to_close(home, s, fonts);
    p.settle(false, 0.);
    home.query.clear();
    home.field.clear();
    home.searching = false;
}

/// (9 Dec) The agent's key laid again over what a tile pressed or landing drew into `r` by itself
/// at Home's foot (key.rs: its fade blended once over what is there).
fn over_key_only(c: &mut Canvas, home: &bento::Home, s: &ui::State, r: Rect) {
    let part = r.intersect(key::area());
    if part.is_empty() || !home.key_stands(s) {
        return;
    }
    let previous = c.clip();
    c.set_clip(previous.intersect(part));
    home.draw_agent_key(c, s);
    c.set_clip(previous);
}

/// (9 Dec) What stands still at Home's foot laid again over what a tile drew into `r` by itself:
/// the agent's key, and the first-run card (it stood over a pressed or landing tile's corner
/// with the tile's own pixels through it).
fn over_key(c: &mut Canvas, home: &bento::Home, s: &ui::State, r: Rect) {
    over_key_only(c, home, s, r);
    if s.setup_shown() && !home.editing {
        let part = r.intersect(bento::Home::setup_card_rect());
        if !part.is_empty() {
            let previous = c.clip();
            c.set_clip(previous.intersect(part));
            home.draw_setup(c, s);
            c.set_clip(previous);
        }
    }
}

/// None of Home was drawn anew: only what lies over it is another.
const NOTHING: Rect = Rect { x0: 0, y0: 0, x1: 0, y1: 0 };
/// Present `r`, which was drawn anew, with the edge over the top as Home has it now.
fn show(c: &mut Canvas, screen: &mut Screen, r: Rect, home: &bento::Home, s: &ui::State) {
    let r = glaze(c, r, home, s);
    screen.show(c, r);
}

/// The edge over the top as Home has it now, and what lies over its foot, laid over `c` where what is under them changed with `r`: what is to be presented.
fn glaze(c: &mut Canvas, r: Rect, home: &bento::Home, s: &ui::State) -> Rect {
    let r = glaze_foot(c, r, home);
    glaze_top(c, r, home, s)
}
fn glaze_foot(c: &mut Canvas, r: Rect, home: &bento::Home) -> Rect {
    let (w, h) = (c.w, c.h);
    FOOT.with(|f| {
        let f = &mut *f.borrow_mut();
        // (while the tiles are moved it is part of every frame: board.rs)
        let need = if home.editing { h } else { (home.bins.over().y0 as usize).clamp(FOOT_TOP, h) };
        let (had, looks) = (f.from.unwrap_or(h), home.bins.stamp());
        let band = Rect::new(0, need.min(had) as i32, w as i32, h as i32);
        let near = r.intersect(band);
        if band.is_empty() || (near.is_empty() && need == had && looks == f.drawn) {
            return r;
        }
        f.clean.resize((h - FOOT_TOP) * w, 0);
        for y in band.y0 as usize..h {
            let (on, own) = (y * w, (y - FOOT_TOP) * w);
            if y < had {
                violet::canvas::copy_u32(&mut f.clean[own..own + w], &c.px[on..on + w]);
                continue;
            }
            if (near.y0..near.y1).contains(&(y as i32)) {
                let (x0, x1) = (near.x0 as usize, near.x1 as usize);
                violet::canvas::copy_u32(&mut f.clean[own + x0..own + x1], &c.px[on + x0..on + x1]);
            }
            violet::canvas::copy_u32(&mut c.px[on..on + w], &f.clean[own..own + w]);
        }
        (f.from, f.drawn) = ((need < h).then_some(need), looks);
        if need < h {
            let clip = c.clip();
            c.set_clip(band);
            home.bins.lay(c);
            c.set_clip(clip);
        } else {
            f.clean = Vec::new();
        }
        r.union(band)
    })
}
fn glaze_top(c: &mut Canvas, r: Rect, home: &bento::Home, _: &ui::State) -> Rect {
    use violet::faceplate::edges;
    let (scroll, w) = (edge_scroll(home), c.w);
    EDGE.with(|e| {
        let e = &mut *e.borrow_mut();
        let need = if scroll.is_some() { UNDER } else { 0 };
        let band = need.max(e.rows);
        if band == 0 {
            return r;
        }
        let fresh = r.intersect(Rect::new(0, 0, w as i32, band as i32));
        if fresh.is_empty() && need == e.rows && scroll.unwrap_or(-1.0) == e.drawn {
            return r;
        }
        // the sharp strip: what was drawn since is sharp on the surface, and so is every row the edge did not cover; the
        // others are the kept ones
        e.clean.resize(UNDER * w, 0);
        for y in 0..band {
            let at = y * w;
            if y >= e.rows {
                violet::canvas::copy_u32(&mut e.clean[at..at + w], &c.px[at..at + w]);
                continue;
            }
            if (fresh.y0..fresh.y1).contains(&(y as i32)) {
                let (x0, x1) = (at + fresh.x0 as usize, at + fresh.x1 as usize);
                violet::canvas::copy_u32(&mut e.clean[x0..x1], &c.px[x0..x1]);
            }
            violet::canvas::copy_u32(&mut c.px[at..at + w], &e.clean[at..at + w]);
        }
        if let Some(scroll) = scroll {
            let clip = c.clip();
            c.set_clip(Rect::new(0, 0, w as i32, need as i32));
            edges::Page::new().head(edges::TIME, scroll).on(violet::faceplate::g().chassis).over(c);
            c.set_clip(clip);
        }
        e.rows = need;
        e.drawn = scroll.unwrap_or(-1.0);
        r.union(Rect::new(0, 0, w as i32, band as i32))
    })
}

/// Keys from the keyboard while Home searches: letters narrow what is found; the black key
/// opens the first result, or asks the agent when nothing matches.
/// The tiles moved from `was` to `home.scroll`: what is on screen is moved with them and only
/// the strip that comes into view (and the mark at the foot, which stays) is drawn anew.
/// Drawing every tile for every frame took most of a frame on the phone.
fn scroll_tiles(c: &mut Canvas, home: &bento::Home, s: &ui::State, fonts: &Fonts, screen: &mut Screen, was: f32, moves: Moves) -> bool {
    // the tiles run to the top of the glass, under the band and the soft edge
    screen.begin_frame();
    unblur(c);
    let whole = !layout_matches_except_scroll(home, s);
    // (from where they stand in the surface, whoever put Home elsewhere since without drawing it: moved from where they were only said to be, Home stood there twice and three times, one part below the other)
    let was = DRAWN_LAYOUT.with(|d| d.borrow().as_ref().map(|sig| sig.scroll_px as f32 / violet::faceplate::SCALE)).unwrap_or(was);
    let moved = meter::part(if whole { "whole" } else { "strip" }, || move_tiles(c, home, s, fonts, was, whole));
    let at_rest = all_at_rest(c, home, s, fonts, moves);
    if moved {
        mark_layout_drawn(home, s);
        meter::part("shown", || show(c, screen, Rect::new(0, 0, violet::W as i32, violet::H as i32), home, s));
    } else {
        // (nothing moved: a tile that came to rest is shown, and the edge lies over what was made sharp for it)
        show(c, screen, at_rest, home, s);
    }
    moved
}

/// `scroll_tiles` without the glass and the present: the screen's rows moved by the whole
/// device pixels Home scrolled from `was` (both on whole device pixels: `bento::snap`), and the
/// strip that came into view drawn there. False when nothing moved. Every tile moves by whole
/// device pixels with its name and its picture (tile.rs `draw_moved`), so the strip meets the
/// rows moved into place with no seam, and Home drawn whole later changes nothing (diag-perf
/// perf-3: names torn at the strip's edge and a pixel jump when Home was next drawn whole).
fn move_tiles(c: &mut Canvas, home: &bento::Home, s: &ui::State, fonts: &Fonts, was: f32, whole: bool) -> bool {
    let r = Rect::new(0, 0, violet::W as i32, violet::H as i32);
    let shift = violet::faceplate::px(home.scroll) - violet::faceplate::px(was);
    if whole || shift.abs() >= r.height() / 2 || home.editing {
        home.draw(c, fonts, s, r);
    } else if shift != 0 {
        let w = c.w;
        let (y0, mut y1) = (r.y0 as usize, r.y1 as usize);
        let n = shift.unsigned_abs() as usize;
        // Skip copying the static Studio setup footer rows when scrolling down because `foot`
        // below covers `card.y0 - n .. r.y1` completely via `draw_setup`.
        let skip_setup_copy = shift > 0
            && s.setup_shown()
            && !home.editing
            && violet::faceplate::studio::on()
            && bento::Home::setup_card_rect().y0 > r.y0 + n as i32;
        if skip_setup_copy {
            y1 = bento::Home::setup_card_rect().y0 as usize;
        }
        if shift > 0 {
            violet::canvas::copy_within_u32(&mut c.px, (y0 + n) * w, y1 * w, y0 * w);
        } else {
            violet::canvas::copy_within_u32(&mut c.px, y0 * w, (y1 - n) * w, (y0 + n) * w);
        }
        let strip = if shift > 0 { Rect::new(0, r.y1 - n as i32, r.x1, r.y1) } else { Rect::new(0, r.y0, r.x1, r.y0 + n as i32) };
        let mut foot = Rect::new(0, 0, 0, 0);
        // (9 Dec) the agent's key stands still over the foot while the tiles move under it: its
        // fade is drawn anew, and the rows it was blended into that moved up out of it
        if home.key_stands(s) {
            foot = foot.union(Rect::new(0, (key::area().y0 - shift.max(0)).max(0), r.x1, r.y1));
        }
        // (9 Dec) the first-run card ("Connect Wi-Fi") stands still at the foot too: the rows it
        // was in were copied up (or down) with the tiles, and showed it again and again on the
        // phone as Home scrolled. Its rows, and those it was copied into, are drawn anew
        if s.setup_shown() && !home.editing {
            // (from the top of its backdrop, 8 pt over the card: the tiles come into view there)
            let card = bento::Home::setup_card_rect();
            let n = shift.abs();
            // (in Studio the foot's box begins where its fade does: faceplate e5e53c9)
            let over = if violet::faceplate::studio::on() { 0 } else { violet::faceplate::px(bento::Home::SETUP_FADE) };
            let top = card.y0 - over - n;
            foot = foot.union(Rect::new(0, top.max(r.y0), r.x1, r.y1));
        }
        if foot.is_empty() {
            c.set_clip(strip);
            home.draw(c, fonts, s, strip);
        } else if strip.touches(foot) {
            let both = strip.union(foot);
            c.set_clip(both);
            home.draw(c, fonts, s, both);
        } else {
            for part in [strip, foot] {
                c.set_clip(part);
                home.draw(c, fonts, s, part);
            }
        }
        c.set_clip(c.bounds());
    } else {
        return false;
    }
    true
}

/// The window the tiles scroll in (logical).
fn grid_view() -> f32 {
    violet::H as f32 / violet::faceplate::SCALE - bento::FIELD_Y
}

/// While the pull still moves (search opening, the keyboard rising) what was typed is drawn into
/// the pull's own picture, which its next frame shows where it is on its way: true then.
fn typed(home: &mut bento::Home, s: &ui::State, keys: Vec<violet::keyboard::Key>, c: &mut Canvas, fonts: &Fonts, screen: &mut Screen, pull: Option<&mut pull::Pull>) -> bool {
    let mut changed = std::mem::take(&mut home.put);
    for key in keys {
        if home.keyboard.emoji_search_input(key) { continue; }
        if key == violet::keyboard::Key::Go {
            if let Some(w) = violet::top::wish(&home.query, true) {
                start_wish(w);
                home.wished = true;
            } else if let Some(target) = home.first_result(&s.apps).and_then(|id| search::Target::resolve(&s.apps, &home.notes, id)) {
                if open_found(&target, s, None) {
                    home.layout.used(&target.name);
                    home.layout.opened(&target.name);
                }
            } else if !home.query.trim().is_empty() {
                let _ = open_agent_draft(&home.query);
            }
        } else {
            changed |= home.field.press(&mut home.keyboard, key, &mut home.query, 256);
        }
    }
    // (a finger that only rests on a key changes nothing one could see. Home hears one thing a turn: with a picture for each it was still busy with them long after the finger had gone, and the key stayed)
    if !changed && home.keyboard.keys_are_drawn() {
        return false;
    }
    // what was typed changes the field and what is found; a held key only the keyboard and
    // the letter that stands above the finger
    // (a menu of the keyboard stands over the page)
    let top = if home.keyboard.reaches_over() { 0 } else if changed { violet::faceplate::px(bento::FIELD_Y) } else { violet::keyboard::TOP - violet::faceplate::px(64.0) };
    let area = Rect::new(0, top, violet::W as i32, violet::H as i32);
    if let Some(p) = pull {
        p.redraw_results(home, s, fonts, area);
        return true;
    }
    home.draw(c, fonts, s, area);
    show(c, screen, area, home, s);
    false
}

/// The city whose time Home shows: the shared setting time.city, chosen in Settings.
fn city() -> &'static str {
    violet::sys("get time.city").parse::<usize>().ok().and_then(|n| CITIES.get(n).copied()).unwrap_or(CITIES[0])
}

/// The time now: UTC from the answer's Date header, the city's offset from its text.
fn fetch(name: &str) -> Result<Glance, String> {
    if cfg!(test) {
        return Err("a test asks nobody".into());
    }
    let url = format!("https://wttr.in/{}?format=%T", name.replace(' ', "+"));
    let r = violet::http::get(&url, &[("User-Agent", "curl/8 (VioletOS Home)")]).map_err(|e| e.to_string())?;
    if r.status != 200 {
        return Err(format!("wttr.in: {}", r.status));
    }
    Ok(Glance {
        utc: r.header("date").and_then(clock::parse_http_date),
        offset: clock::parse_offset(&r.text()),
        at: Instant::now(),
        city: name.to_string(),
    })
}

/// "TITLE<TAB>TEXT" lines from "notifications": the newest, as "Title · text".
fn latest_notice(lines: &str) -> Option<String> {
    let (title, text) = lines.lines().filter_map(|l| l.split_once('\t')).last()?;
    Some(format!("{title} · {text}"))
}

/// (24 Dec) What search can do itself, without the agent: a timer. It counts at the phone's top edge (apps/open/topedge).
fn start_wish(w: violet::top::Wish) {
    use violet::top::{self, Say, Wish};
    violet::haptic("commit");
    match w {
        Wish::Timer(seconds) => {
            if !top::say("timer", &Say::timer(seconds)) {
                println!("home: no top edge to show a timer");
            }
        }
        Wish::StopTimer => top::hush("timer"),
    }
}

fn open_agent_draft(request: &str) -> std::io::Result<()> {
    open_agent_draft_from(request, None)
}

/// (9 Dec, night, the owner: "when I tap Ask Violet it just opens instantly") the agent grows out
/// of the key it was asked from, as an app out of its tile.
fn open_agent_draft_from(request: &str, from: Option<violet::Rect>) -> std::io::Result<()> {
    violet::faceplate::write_agent_draft(request)?;
    match violet::sys(&violet_out_of(from)).trim() {
        "ok" => Ok(()),
        answer => Err(std::io::Error::other(answer.to_string())),
    }
}

/// The command that has Violet come in front, out of what was touched here.
fn violet_out_of(from: Option<violet::Rect>) -> String {
    from.map_or_else(|| "open /apps/agent".into(), |r| format!("open /apps/agent {} {} {} {}", r.x0, r.y0, r.width(), r.height()))
}

/// What an application is called on Home.
fn called(app: &ui::App) -> String {
    edit::renamed(&app.name).unwrap_or_else(|| ui::display_label(app).to_string())
}

/// `command` brings the application `id`, called `title`, in front. False: it does not open, and that is said.
fn opens(id: &str, title: &str, command: &str) -> bool {
    let answer = violet::sys(command);
    if answer.trim() != "ok" {
        wont_open(id, title, &answer);
    }
    answer.trim() == "ok"
}

/// An application does not open: said at the top edge, where the phone says everything. (It was kept for a line on Home that nothing draws any more: one touched a tile, and nothing happened.)
fn wont_open(id: &str, title: &str, answer: &str) {
    println!("home: {id} does not open: {}", answer.trim());
    violet::top::say("opens", &violet::top::Say::note(&format!("{title} did not open"), why(answer)).sign(&format!("app:{id}")));
}
/// What was found is opened, a page of Settings where it is one. False: it does not open, and that is said.
fn open_found(target: &search::Target, s: &ui::State, origin: Option<Rect>) -> bool {
    let answer = target.open(&s.apps, origin, violet::sys);
    if answer.trim() != "ok" {
        let title = s.apps.iter().find(|a| a.name == target.name).map_or_else(|| "Settings".into(), called);
        wont_open(&target.name, &title, &answer);
    }
    answer.trim() == "ok"
}
fn why(answer: &str) -> &'static str {
    if answer.contains("still being checked") {
        "The phone is still checking it. One moment"
    } else if answer.contains("too many apps") || answer.contains("memory") {
        "Too much is open right now"
    } else {
        "Try it once more"
    }
}

fn send_agent_cmd(seq: &mut u32, cmd: &str) -> String {
    *seq = seq.wrapping_add(1);
    violet::sys(&format!("set agent.cmd {}-{}:{cmd}", std::process::id(), *seq))
}

/// Snapshot of the layout geometry that the Home surface `c` was last full-drawn for.
fn should_defer_layout_reload(editing: bool, has_drag: bool) -> bool {
    editing || has_drag
}

fn should_defer_press_release(searching: bool, pressed: Option<usize>, up: Option<usize>, apps: &[ui::App]) -> bool {
    !searching
        && pressed.is_some()
        && pressed == up
        && pressed.and_then(|i| apps.get(i)).is_some_and(|a| !edit::is_suggestion(a))
}

#[allow(clippy::too_many_arguments)]
fn launch_app_tile_with<F, H>(
    home: &mut bento::Home,
    s: &ui::State,
    press: &mut Option<press::Press>,
    i: usize,
    name: &str,
    path: &str,
    sys_fn: &mut F,
    haptic_fn: &mut H,
) -> Result<(), String>
where
    F: FnMut(&str) -> String,
    H: FnMut(&str),
{
    // (its window comes out of the tile as it stands pressed on the glass)
    let origin = home.tile_rect(i).filter(|_| !home.searching)
        .map(|r| press.as_ref().filter(|p| p.name == name && p.rect == r).map_or(r, |p| p.stands()));
    let command = origin.map_or_else(
        || format!("open {path}"),
        |r| format!("open {path} {} {} {} {}", r.x0, r.y0, r.width(), r.height()),
    );
    let answer = sys_fn(&command);
    if answer != "ok" {
        if let Some(p) = press.as_mut().filter(|p| p.down && p.name == name) {
            p.release(home, s);
        }
        return Err(answer);
    }
    home.layout.used(name);
    home.layout.opened(name);
    if let Some(p) = press.as_mut().filter(|p| p.down && p.name == name) {
        p.freeze();
    }
    haptic_fn("press");
    Ok(())
}

fn record_home_installations(layout: &mut edit::Layout, installed: &[ui::App]) -> bool {
    let mirrored = violet::sys("get twin.layout_rev").trim().parse::<u64>().is_ok();
    record_installations(layout, installed, mirrored)
}

/// The same, known already whether the layout is a real phone's (`mirrored`, since.rs).
fn record_installations(layout: &mut edit::Layout, installed: &[ui::App], mirrored: bool) -> bool {
    if mirrored {
        layout.sync_mirrored_installations(installed);
        false
    } else {
        layout.record_installations(installed)
    }
}

/// Applies a freshly loaded `edit::Layout` into `home` and `s`, returning `true` when
/// visible apps, tile sizes, custom names, badges, recent items, games, or index mode changed.
#[allow(clippy::too_many_arguments)]
fn apply_reloaded_layout(
    home: &mut bento::Home,
    s: &mut ui::State,
    installed: &[ui::App],
    visit: usize,
    art: &mut ui::Art,
    fonts: &Fonts,
    landing: &mut Option<land::Landing>,
    stage: &mut stage::Stage,
    loaded: edit::Layout,
    external: bool,
    names_loader: &mut impl FnMut(&mut edit::Layout, &[ui::App]),
) -> bool {
    let snap = HomeVisualSnapshot::of(home, s);
    home.layout = loaded;
    if !external {
        let _ = record_home_installations(&mut home.layout, installed);
    }
    s.apps = shown_once(home, s, installed, visit);
    names_loader(&mut home.layout, &s.apps);
    if snap.differs_from(home, s, false) {
        home.clear_tile_cache();
        pull::forget();
        art.prepare(fonts, &s.apps);
        home.arrange_for(&s.apps, s);
        drop_landing(landing, stage);
        land::publish(home, s);
        true
    } else {
        false
    }
}

#[allow(clippy::too_many_arguments)]
fn reload_layout_into_home(
    home: &mut bento::Home,
    s: &mut ui::State,
    installed: &[ui::App],
    visit: usize,
    art: &mut ui::Art,
    fonts: &Fonts,
    landing: &mut Option<land::Landing>,
    stage: &mut stage::Stage,
) -> bool {
    edit::invalidate_image_apps();
    let (loaded, external) = edit::Layout::load_checking_external();
    apply_reloaded_layout(
        home,
        s,
        installed,
        visit,
        art,
        fonts,
        landing,
        stage,
        loaded,
        external,
        &mut |layout, apps| layout.read_names(apps.iter().map(|a| a.name.as_str())),
    )
}

/// Snapshot of all Home layout and appearance state that affects tile placement,
/// sizes, names, badges, or artwork, used to detect live reloads cleanly.
#[derive(Clone, PartialEq)]
struct HomeVisualSnapshot {
    apps: Vec<ui::App>,
    cells: Vec<bento::Cell>,
    sizes: std::collections::HashMap<String, bento::TileSize>,
    names: std::collections::HashMap<String, String>,
    new_apps: std::collections::HashSet<String>,
    recent: Vec<String>,
    games: Vec<String>,
    index: bool,
    look_id: usize,
}

impl HomeVisualSnapshot {
    fn of(home: &bento::Home, s: &ui::State) -> Self {
        Self {
            apps: s.apps.clone(),
            cells: home.cells.clone(),
            sizes: home.layout.sizes.clone(),
            names: home.layout.names.clone(),
            new_apps: home.layout.new_apps.clone(),
            recent: home.layout.recent.clone(),
            games: home.layout.games.clone(),
            index: home.index,
            look_id: violet::faceplate::look() as *const _ as usize,
        }
    }

    fn differs_from(&self, home: &bento::Home, s: &ui::State, look_changed: bool) -> bool {
        look_changed
            || self.apps != s.apps
            || self.sizes != home.layout.sizes
            || self.names != home.layout.names
            || self.new_apps != home.layout.new_apps
            || self.recent != home.layout.recent
            || self.games != home.layout.games
            || self.index != home.index
            || self.look_id != (violet::faceplate::look() as *const _ as usize)
    }
}

/// Partial redraws (`pictures` icon updates, `scroll_tiles` pixel copies) are only valid
/// while `DRAWN_LAYOUT` matches the current `layout_sig(home, s)`; and only then is Home in front
/// again as it stands in its surface (FOCUS_GAINED), so all that can change while nobody draws is
/// in it. (The lamps are not: `running` is asked for, and drawn, once Home is in front.)
#[derive(Clone, Debug, PartialEq, Eq)]
struct LayoutSig {
    grid_y_px: i32,
    scroll_px: i32,
    cells: Vec<bento::Cell>,
    /// The tiles, and which of them are marked as new (until the application is opened).
    apps: Vec<(String, bool)>,
    cards: (Option<update_card::Banner>, Option<mac_offer::Offer>, Option<violet::faceplate::building::Build>),
    names_gen: u64,
    look_id: usize,
    index: bool,
    /// What stands at the foot until the phone is set up. (Not while Violet listens, so it goes and comes with her: after a pull to her and
    /// back Home stood there without it, but for the squares of the pictures that moved over it.)
    setup: Option<(ui::Setup, bool)>,
}

thread_local! {
    static DRAWN_LAYOUT: std::cell::RefCell<Option<LayoutSig>> = const { std::cell::RefCell::new(None) };
}

fn layout_sig(home: &bento::Home, s: &ui::State) -> LayoutSig {
    LayoutSig {
        grid_y_px: violet::faceplate::px(bento::grid_y()),
        scroll_px: violet::faceplate::px(home.scroll),
        cells: home.cells.clone(),
        apps: s.apps.iter().map(|a| (a.name.clone(), home.layout.new_apps.contains(&a.name))).collect(),
        cards: (s.update.clone(), s.mac_offer.clone(), s.build.clone()),
        names_gen: edit::names_gen(),
        look_id: violet::faceplate::look() as *const _ as usize,
        index: home.index,
        setup: s.setup_shown().then(|| (s.setup, bento::Home::setup_joining(s))),
    }
}

fn mark_layout_drawn(home: &bento::Home, s: &ui::State) {
    let sig = layout_sig(home, s);
    DRAWN_LAYOUT.with(|d| *d.borrow_mut() = Some(sig));
}

fn layout_matches_canvas(home: &bento::Home, s: &ui::State) -> bool {
    let cur = layout_sig(home, s);
    DRAWN_LAYOUT.with(|d| d.borrow().as_ref() == Some(&cur))
}

fn layout_matches_except_scroll(home: &bento::Home, s: &ui::State) -> bool {
    let mut cur = layout_sig(home, s);
    DRAWN_LAYOUT.with(|d| {
        d.borrow().as_ref().is_some_and(|prev| {
            cur.scroll_px = prev.scroll_px;
            *prev == cur
        })
    })
}

/// The offer whose system the owner kept since the phone started.
static KEPT_NOW: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// The Agent looks every few seconds only: until then it says that a system just kept is still
/// being tried, and its card would offer Keep again, and a restart that no longer goes back.
fn still_trying(offer: &mac_offer::Offer, kept: Option<&str>) -> bool {
    matches!(offer.state, mac_offer::OfferState::Trying(_)) && !offer.offer_id.is_empty() && kept == Some(offer.offer_id.as_str())
}

/// Suppresses an already-in-flight poll from resurrecting a `mac_offer` that the user
/// just dismissed on Home before Agent's 100 ms `agent.cmd` poll processes `offer_dismiss`.
fn filter_dismissed_offer(
    offer: Option<mac_offer::Offer>,
    dismissed: &mut Option<(String, String, Instant)>,
) -> Option<mac_offer::Offer> {
    const GRACE: Duration = Duration::from_millis(1500);
    let Some(o) = offer.filter(|o| !still_trying(o, KEPT_NOW.lock().unwrap().as_deref())) else {
        *dismissed = None;
        return None;
    };
    if let Some((ref id, ref title, at)) = *dismissed {
        let same = if !id.is_empty() && !o.offer_id.is_empty() {
            *id == o.offer_id
        } else {
            *title == o.title
        };
        if same && at.elapsed() < GRACE {
            return None;
        }
        *dismissed = None;
    }
    Some(o)
}

/// (9 Dec) Home is told of the build on Home (build.rs): kept in its state, its picture begins
/// drawing itself when it appears. True when the tiles moved (it came or went): Home is arranged
/// anew.
fn take_build(home: &mut bento::Home, s: &mut ui::State, build: Option<violet::faceplate::building::Build>, boot_at: Instant) -> bool {
    use violet::faceplate::building::Stage;
    // (it has its tile already, though the agent has not said so yet: `has_come`)
    let come = |b: &violet::faceplate::building::Build| home.come.as_ref() == Some(&b.title) && matches!(b.stage, Stage::Ready | Stage::Installing);
    let build = build.filter(|b| !come(b));
    // (what is installed is said for a while, and begins nothing: its flower is on its way to being the app's sign)
    if s.build.is_none() && build.as_ref().is_some_and(|b| b.stage != Stage::Installed) {
        home.build_began = boot_at.elapsed().as_secs_f64() * 1000.0;
        home.come = None;
    }
    // (9 Dec) installed: for a moment the agent's key says the app is on Home (key.rs)
    if let Some(title) = key::installed(s.build.as_ref(), build.as_ref()) {
        build::arrives(&title);
        s.built = Some((title, Instant::now()));
    }
    // (that it was installed is no tile: the app itself is on Home)
    s.build = build.filter(|b| b.stage != violet::faceplate::building::Stage::Installed);
    let moved = build::show(s.build.as_ref());
    if moved {
        home.arrange_for(&s.apps, s);
    }
    moved
}

/// The app that is being put on the phone is among its apps now: that tile is it, and there is no second one for the build until the agent has said that it is installed.
fn has_come(home: &mut bento::Home, s: &mut ui::State, build: Option<&violet::faceplate::building::Build>, installed: &[ui::App]) {
    let Some(title) = build.filter(|b| s.build.is_some() && matches!(b.stage, violet::faceplate::building::Stage::Ready | violet::faceplate::building::Stage::Installing)).map(|b| b.title.clone()) else { return };
    let among = |apps: &[ui::App]| apps.iter().any(|a| a.title == title);
    if among(installed) && !among(&s.apps) && home.tried.as_ref() != Some(&title) {
        build::arrives(&title);
        s.built = Some((title.clone(), Instant::now()));
        home.come = Some(title);
    }
}

/// The apps that have a tile. One that came while it was still being made was only tried there (her Mac's own preview does that, on the phone it shows): it has no tile beside that of its build
/// until it is installed.
fn shown_once(home: &mut bento::Home, s: &ui::State, installed: &[ui::App], visit: usize) -> Vec<ui::App> {
    let mut apps = home.layout.visible(installed, visit);
    match &s.build {
        None => home.tried = None,
        Some(b) => {
            let there = |apps: &[ui::App]| apps.iter().any(|a| a.title == b.title);
            if home.tried.as_ref() != Some(&b.title) {
                let made = matches!(b.stage, violet::faceplate::building::Stage::Building | violet::faceplate::building::Stage::Queued);
                home.tried = (made && there(&apps) && !there(&s.apps)).then(|| b.title.clone());
            }
        }
    }
    if let Some(title) = &home.tried {
        apps.retain(|a| a.title != *title);
    }
    apps
}

/// The same from a poll. One read before Home itself read it again (an app was installed since: `epochs`, the poll's
/// and Home's) would bring an ended build back.
fn take_polled_build(home: &mut bento::Home, s: &mut ui::State, build: Option<violet::faceplate::building::Build>, epochs: (u64, u64), boot_at: Instant) -> bool {
    epochs.0 == epochs.1 && take_build(home, s, build, boot_at)
}

fn take_update(home: &mut bento::Home, s: &mut ui::State, banner: Option<update_card::Banner>) -> bool {
    if s.update != banner {
        update_card::tell_the_edge(banner.as_ref());
    }
    s.update = banner;
    let moved = update_card::show(s.update.as_ref());
    if moved {
        home.arrange_for(&s.apps, s);
    }
    moved
}

/// How long after a card came, went or grew by itself a touch presses nothing that it moved: the
/// finger was on its way to what stood there before.
const SLID_FOR: Duration = Duration::from_millis(700);

/// Whether what is under a finger that came down at `at` has only just slid there, or come out from
/// under an offer's sheet that closed by itself (`unsheeted`; its keys lie over the agent's).
fn slid_under(hit: usize, slid: Option<Instant>, unsheeted: Option<Instant>, at: Instant) -> bool {
    let just = |t: Option<Instant>| t.is_some_and(|t| at.saturating_duration_since(t) < SLID_FOR);
    let moves = hit < ui::FIXED || matches!(hit, ui::UPDATE | ui::MAC_OFFER | ui::MAC_OFFER_DISMISS | ui::BUILD);
    moves && just(slid) || just(unsheeted)
}

/// Where what was hit as `i` among the tiles `was` stands among those `now`: none if it is gone.
fn still_the_tile(i: usize, was: &[ui::App], now: &[ui::App]) -> Option<usize> {
    match was.get(i) {
        Some(app) => now.iter().position(|a| a.name == app.name),
        None => Some(i),
    }
}

/// Display asks over this screen about the system in the other slot or the one being tried, and the
/// answer takes its time: on a thread of its own.
fn ask_display(act: mac_offer::Act, offer: Option<&mac_offer::Offer>) {
    let id = offer.map(|o| o.offer_id.clone());
    let keep = act == mac_offer::Act::Keep;
    println!("home: {}", if keep { "keeping the system being tried" } else { "going back to the system from before" });
    std::thread::spawn(move || {
        let answer = if keep { violet::previous::keep() } else { violet::previous::go_back() };
        if keep && answer == Ok(true) {
            // (the next look at the offers takes the card away, within half a second)
            *KEPT_NOW.lock().unwrap() = id;
        }
        match answer {
            Ok(yes) => println!("home: {}: {}", if keep { "keep" } else { "go back" }, if yes { "allowed" } else { "not approved" }),
            Err(why) => {
                println!("home: {why}");
                let _ = violet::sys(&format!("notify {why}"));
            }
        }
    });
}

/// (25 Dec, the owner, of the black "Building …" tile and the white card from the Mac over Home's tiles: "you get this white
/// thing on the home screen … which came from a previous design", "get rid of that as well") Where the phone has a top edge
/// that speaks, nothing stands over the tiles: it says how far a build is (the agent's edge.rs), asks, and has the keys
/// the cards had (`mac_offer::at_the_edge`, `update_card::at_the_edge`). The cards are for a phone without one.
pub fn the_edge_speaks() -> bool {
    #[cfg(test)]
    if let Some(it) = phone::edge() {
        return it;
    }
    static IT: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *IT.get_or_init(|| std::path::Path::new("/apps/topedge").exists())
}

fn restart() {
    if violet::sys("power reboot") != "ok" {
        let _ = violet::sys("power off");
    }
}

fn take_mac_offer(home: &mut bento::Home, s: &mut ui::State, offer: Option<mac_offer::Offer>) -> bool {
    if s.offer_sheet.as_ref().is_some_and(|sheet| !sheet.stands(offer.as_ref())) {
        s.offer_sheet = None;
    }
    if the_edge_speaks() && s.mac_offer != offer {
        mac_offer::tell_the_edge(s.mac_offer.as_ref(), offer.as_ref());
    }
    s.mac_offer = offer;
    let moved = mac_offer::show(s.mac_offer.as_ref());
    if moved {
        home.arrange_for(&s.apps, s);
    }
    moved
}

fn main() {
    violet::faceplate::look::dark_too();
    // what of the OS Store was put on a moment ago or is only tried; something that was being tried as the phone went off is put back first
    let worn = changed::Worn::begin();
    lives(worn, Screen::open().expect("no screen"), violet::events().expect("no events"));
}

/// Home, on this screen, as long as something can happen to it.
fn lives(mut worn: changed::Worn, mut screen: Screen, events: violet::Events) {
    let fonts = Fonts::load();
    let mut c = screen.canvas();
    let mut art = ui::Art::new();
    let mut s = ui::State {
        now: None,
        apps: Vec::new(),
        running: Default::default(),
        pressed: None,
        notice: None,
        can_lock: false,
        shield: Default::default(),
        wifi: ui::WifiStatus::Loading,
        wifi_name: String::new(),
        wifi_joining: false,
        battery: -1,
        charging: false,
        listening: false,
        agent: Default::default(),
        setup: ui::Setup::Ready,
        anim_tick: 0,
        row_scroll: [0; ui::CATEGORY_COUNT],
        build: None,
        built: None,
        update: None,
        mac_offer: None,
        offer_sheet: None,
        changed: changed::at_start(Instant::now()),
    };
    // said at the phone's top edge, where there is one that speaks; else Home says it at its foot
    let at_the_edge = s.changed.take_if(|c| violet::top::say("changed", &c.said()));
    let mut drag: Option<Drag> = None;
    // when the cards over the tiles last moved what stands under them (`slid_under`)
    let mut slid: Option<Instant> = None;
    let mut unsheeted: Option<Instant> = None;
    let mut home = bento::Home::new();
    let mut pull: Option<pull::Pull> = None;
    // the pull's frames for the log (how many, the first's time and the longest, ms)
    let mut pull_meter = (0u32, 0.0f32, 0.0f32, 0.0f32, 0.0f32);
    // an app chosen from search: search closes first, and the app opens out of its tile on Home
    // a moment later (os/shell.js: `closeSearch(); setTimeout(() => os.open(id), 240)`)
    let mut pending_open: Option<(search::Target, Instant)> = None;
    let mut glance: Option<Glance> = None;
    let mut cmd_seq: u32 = 0;
    let (tx, glances) = mpsc::channel::<Result<Glance, String>>();
    let refresh = move || {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(fetch(city()));
        });
    };
    let poll_agent = |s: &mut ui::State, include_idle_line: bool| {
        let ui_val = violet::sys("get agent.ui");
        let is_idle = ui_val.contains("|idle|") || ui_val.trim().is_empty();
        let line_val = if !is_idle || include_idle_line {
            let v = violet::sys("get agent.line");
            if v.starts_with("error ") || v == "empty" {
                String::new()
            } else {
                v
            }
        } else {
            s.agent.line.replace(' ', "~")
        };
        let mut parsed = ui::AgentUi::parse(&ui_val, &line_val, s.shield.linked);
        // (9 Dec) whether it thinks, for the agent's key (key.rs): agent.isle's third word, as the
        // island has it; asked only while the look has a key
        if key::form().is_some() {
            parsed.thinking = violet::sys("get agent.isle").split('|').nth(2) == Some("1");
        }
        s.agent = parsed;
        let offer = mac_offer::Offer::read();
        if the_edge_speaks() && s.mac_offer != offer {
            mac_offer::tell_the_edge(s.mac_offer.as_ref(), offer.as_ref());
        }
        s.mac_offer = offer;
    };
    let boot_at = Instant::now();
    let discovered_update = update_card::spawn_checker();
    let read_update_banner = {
        let discovered_update = std::sync::Arc::clone(&discovered_update);
        move || -> Option<update_card::Banner> {
            let setting = violet::sys("get ui.update");
            let found = *discovered_update.lock().unwrap();
            update_card::resolve(&setting, found, update_card::current_system_version())
        }
    };
    let read_update_for_status = read_update_banner.clone();
    let status_with_nonvisual = move |s: &mut ui::State, include_nonvisual: bool| {
        s.apps = ui::apps(&catalogue());
        let st = violet::fields(&violet::sys("status"));
        s.listening = st.get("listening").is_some_and(|v| v == "1");
        let st_batt = st.get("battery").and_then(|v| v.parse::<i32>().ok()).filter(|b| (0..=100).contains(b));
        if let Some(b) = st_batt {
            s.battery = b;
        }
        if !s.agent.active() && (include_nonvisual || cfg!(not(target_env = "musl")) || st_batt.is_none()) {
            let pw = violet::fields(&violet::sys("power"));
            if let Some(b) = pw.get("battery").and_then(|v| v.parse::<i32>().ok()).filter(|b| (0..=100).contains(b)) {
                s.battery = b;
            }
            s.charging = pw.get("charge").is_some_and(|v| v == "charging" || v == "full");
        }
        s.running = violet::sys("running").split_whitespace().map(String::from).collect();
        if include_nonvisual {
            s.notice = latest_notice(&violet::sys("notifications"));
            s.can_lock = violet::fields(&violet::sys("passcode")).get("set").is_some_and(|v| v == "1");
        }
        let sh = violet::fields(&violet::sys("shield"));
        s.shield = ui::Shield {
            known: sh.contains_key("linked"),
            on: sh.get("on").is_some_and(|v| v == "1"),
            linked: sh.get("linked").is_some_and(|v| v == "1"),
            warnings: sh.get("warnings").and_then(|v| v.parse().ok()).unwrap_or(0),
        };
        let w = violet::wifi::state();
        s.wifi = if w.connected != 0 {
            ui::WifiStatus::Connected
        } else if w.busy.is_some() || boot_at.elapsed() < Duration::from_secs(20) {
            ui::WifiStatus::Loading
        } else {
            ui::WifiStatus::Off
        };
        s.wifi_name = String::from_utf8_lossy(&w.ssid).trim().to_string();
        s.wifi_joining = w.busy.as_deref() == Some("joining");
        let emulator = st.get("emulator").is_some_and(|v| v == "1");
        s.setup = ui::Setup::needed_for(&w, st.get("paired").map(|v| v == "1"), emulator);
        // (9 Dec) the build on Home, as the agent tells it (build.rs)
        s.build = violet::faceplate::building::read();
        let update = read_update_for_status();
        if s.update != update {
            update_card::tell_the_edge(update.as_ref());
        }
        s.update = update;
        poll_agent(s, true);
    };
    let draw = |c: &mut Canvas, s: &mut ui::State, home: &bento::Home, glance: &Option<Glance>, screen: &mut Screen| {
        s.now = glance.as_ref().and_then(|g| g.now());
        // (search's picture drawn ahead is drawn again only when what it shows changes:
        // pull.rs `results_sig`)
        let all = c.bounds();
        home.draw(c, &fonts, s, all);
        mark_layout_drawn(home, s);
        violet::frame::paced();
        show(c, screen, all, home, s);
    };
    // Home drawn whole apart and put into its surface only where it changed, a row at a time
    // (land.rs `draw_apart`): wherever an application may be opening or closing over it, which
    // reads Home's surface at any moment (its hand-over to Home as a window is let go, a status
    // that changed while it is behind)
    let draw_settled = |c: &mut Canvas, s: &mut ui::State, home: &bento::Home, glance: &Option<Glance>, screen: &mut Screen, stage: &mut stage::Stage| {
        s.now = glance.as_ref().and_then(|g| g.now());
        let all = c.bounds();
        let mut apart = stage.screen();
        land::draw_apart(c, &mut apart, all, |cv, r| home.draw(cv, &fonts, s, r));
        stage.keep_screen(apart);
        mark_layout_drawn(home, s);
        violet::frame::paced();
        show(c, screen, all, home, s);
    };
    status_with_nonvisual(&mut s, false);
    update_card::show(s.update.as_ref());
    mac_offer::show(s.mac_offer.as_ref());
    // (one installed before Home started is not announced)
    s.build = s.build.take().filter(|b| b.stage != violet::faceplate::building::Stage::Installed);
    build::show(s.build.as_ref());
    let mut installed=s.apps.clone();
    record_home_installations(&mut home.layout, &installed);
    let mut visit=0usize;
    home.index=violet::faceplate::look().is("home","index");
    pull::read_spring();
    s.apps=home.layout.visible(&installed,visit);
    home.layout.read_names(s.apps.iter().map(|a| a.name.as_str()));
    art.prepare(&fonts, &s.apps);
    let (requests, pending) = mpsc::channel::<(bool, u64, ui::State)>();
    let (updates, snapshots) = mpsc::channel::<(bool, u64, ui::State)>();
    std::thread::spawn(move || {
        while let Ok((full, epoch, mut state)) = pending.recv() {
            if full { status_with_nonvisual(&mut state, true) } else { poll_agent(&mut state, false) }
            if updates.send((full, epoch, state)).is_err() { break; }
        }
    });
    let mut apps_epoch: u64 = 0;
    let mut deferred_layout_reload = false;
    let mut polling = false;
    // search's picture and the canvases Home wants are all made ahead (Home may sleep)
    let mut ahead_done = false;
    home.arrange_for(&s.apps, &s);
    refresh();
    let mut whats_new_screen: Option<whats_new::Screen> = None;
    let mut pending_whatsnew_seen: Option<u32> = None;
    let mut whats_new_boil_last = Instant::now();
    {
        let running = update_card::current_system_version();
        let seen = whats_new::read_seen_from(std::path::Path::new(whats_new::SEEN_PATH));
        let notes = whats_new::load_notes();
        match whats_new::decide_on_start(running, seen, notes.is_some()) {
            whats_new::StartDecision::SilentSeed(v) => {
                if !whats_new::is_trial() {
                    let _ = whats_new::write_seen_to(std::path::Path::new(whats_new::SEEN_PATH), v);
                } else {
                    pending_whatsnew_seen = Some(v);
                }
            }
            whats_new::StartDecision::Show => {
                if let Some(n) = notes {
                    whats_new_screen = Some(whats_new::Screen::open(n, running, Instant::now()));
                }
            }
            whats_new::StartDecision::Skip => {}
        }
    }
    draw(&mut c, &mut s, &home, &glance, &mut screen);
    if let Some(wn) = whats_new_screen.as_ref() {
        let all = c.bounds();
        wn.draw(&mut c, &home.fonts, Instant::now());
        show(&mut c, &mut screen, all, &home, &s);
    }
    land::publish(&home, &s);
    println!("home: ready");
    if requests.send((true, apps_epoch, s.clone())).is_ok() {
        polling = true;
    }
    let mut online = false;
    let mut last_fetch = Instant::now();
    let mut last_status = Instant::now();
    // (9 Dec) what the agent's key said when it was last drawn (key.rs)
    let mut key_said: Option<key::Doing> = None;
    let mut last_agent = Instant::now();
    let mut shown_tick = None;
    let mut focused = true;
    const DISPLAY_PERIOD: Duration = Duration::from_micros(16_667);
    let mut pull_needs_draw = false;
    let mut drag_was_scroll: Option<f32> = None;
    let mut frame_due_at: Option<Instant> = None;
    let mut deferred_event = None;
    let mut on_keys = false;
    // A finger that came down in the bottom edge while searching: where, and whether it has
    // already closed the search (os/shell.js: the edge goes back to Home's tiles).
    let mut edge: Option<(i32, i32, bool)> = None;
    let mut last_sound = Instant::now();
    let (sound_watch, sound_latest) = spawn_sound_poller();
    // Home while its tiles can be moved (board.rs), and for as long as one goes into the trash or comes out of it; what was thrown away and is not gone yet (app_remove.rs); and whether the top edge says Done
    let mut board = board::Board::default();
    board.done_here = !done_at_the_edge();
    let mut throws = app_remove::Throws::default();
    let mut says_done = false;
    // the phone says of every finger where it is
    let mut several = false;
    // what the phone says of its apps, asked as a finger stays on a tile (hold.rs)
    let mut knows: Option<std::sync::mpsc::Receiver<hold::Knows>> = None;
    // the canvases something is drawn apart in, made ahead while Home is at rest (not after memory ran low, until Home
    // is shown anew)
    let mut stage = stage::Stage::default();
    let mut ahead = true;
    // frames, the time drawing them, the first and the last: for the log
    let mut edit_meter = (0u32, Duration::ZERO, Instant::now(), Instant::now());
    // the tiles' physics: thrown, and past the foot it gives and comes back (the top is the
    // way to search, so the tiles stop there)
    let mut grid = violet::faceplate::scroll::Scroller::new(grid_view(), 0.0).hard_start(true);
    // a frame under a finger had the tiles at their top before a touch said so
    let mut led_to_top = false;
    // frames of a coast, its first and last, the longest gap
    let mut coast = (0u32, Instant::now(), Instant::now(), Duration::ZERO);
    // an application that has just landed in its tile: the tile giving way and coming back
    let mut landing: Option<land::Landing> = None;
    let mut install_arrival_pending = false;
    // a tile pressed, going down and coming back on the press spring (press.rs)
    let mut press: Option<press::Press> = None;
    let mut given_up: Option<usize> = None;
    // Settings asked for tiles that can be moved; the sheet for another name (rename.rs)
    let mut wants_edit = false;
    let mut renaming: Option<rename::Rename> = None;
    // what came while a tile was going, looked at once it is gone
    let mut owed: std::collections::VecDeque<violet::Event> = Default::default();
    // a touch on the keyboard of the Rename sheet, until it lifts
    let mut rename_keys = false;
    // Home changed while a sheet stood over it: drawn whole once they are gone
    let mut owe_draw = false;
    // what changed while Home was behind: found out on a thread, taken over once nothing is touched
    // (since.rs)
    let mut catch_up = since::CatchUp::default();
    let looker = since::Looker::start(read_update_banner);
    // (the weather is read again when Home is seen once more after two minutes)
    let fetch_again = |last_fetch: &mut Instant, glance: &Option<Glance>| {
        if last_fetch.elapsed() > Duration::from_secs(120) || (cfg!(not(target_env = "musl")) && glance.as_ref().is_some_and(|g| g.city != city())) {
            *last_fetch = Instant::now();
            refresh();
        }
    };
    // Briefly suppresses in-flight poll results for a `mac_offer` the user just dismissed on Home.
    let mut dismissed_offer: Option<(String, String, Instant)> = None;
    // when the loop woke last: what it stood still for is told in the log (violet::shop::meter)
    let mut turn: Option<Instant> = None;
    // (26 Dec) since when the search is wanted: the field in what is pulled down from the phone's top edge was touched. It opens once
    // nothing is on its way here any more (the window of what was in front goes home first)
    let mut search_wanted: Option<Instant> = None;
    let mut sits = sits::Sits::default();
    // the pictures go on in time while the tiles move, and nobody draws them: they are looked after once all is at rest
    let mut missed = Missed::default();
    loop {
        if let Some(woke) = turn.take() {
            meter::turn("home", woke);
        }
        let mut showed_frame = false;
        let gives_back = board.gives_back();
        // (search has the glass to its foot)
        if (home.searching || pull.is_some()) && home.bins.shown() {
            throws.left();
            home.bins.has = false;
            home.bins.falls(Instant::now());
        }
        // what was thrown away is deleted once it cannot be had back any more
        if throws.due(&home.layout, focused, Instant::now()).is_some() {
            let now = Instant::now();
            match throws.turn(&mut home.layout, focused, now, app_remove::delete) {
                Some(app_remove::Came::Over) => {
                    board.keeps_no_more(&mut home, &s, now);
                    if !home.editing {
                        board.forget();
                    }
                }
                Some(app_remove::Came::Gone { id, deleted }) => {
                    println!("home: {id} is gone{}", if deleted { " from the phone" } else { " from Home" });
                    if deleted {
                        // (before the runtime says so, and whatever was asked before)
                        installed.retain(|a| a.name != id);
                        apps_epoch = apps_epoch.wrapping_add(1);
                    }
                }
                Some(app_remove::Came::Stays { id, title, why }) => {
                    println!("home: {id} stays: {why}");
                    violet::top::say("stays", &violet::top::Say::note(&format!("{title} could not be removed"), &why).sign(&format!("app:{id}")));
                    s.apps = shown_once(&mut home, &s, &installed, visit);
                    home.arrange_for(&s.apps, &s);
                    if home.editing { board.changes(&mut home, &s, now) } else { owe_draw = true }
                }
                None => {}
            }
        }
        // Done stands at the phone's top edge as long as the tiles can be moved (a name that is written has Save and Cancel of its own)
        let wants_done = home.editing && !board.ending() && renaming.is_none() && done_at_the_edge();
        if std::mem::replace(&mut says_done, wants_done) != wants_done {
            beside::says(move || if wants_done {
                violet::top::say("edit", &violet::top::Say::word("Done", violet::top::With::Nothing).sign("check"));
            } else {
                violet::top::hush("edit");
            });
        }
        // (and Violet, for whom that is wanted, goes from there as long as something else has it)
        sits.says(!home.searching && !home.editing && !home.bins.shown() && s.offer_sheet.is_none() && renaming.is_none() && whats_new_screen.is_none() && pull.is_none() && !s.setup_shown() && key::form().is_none());
        let pictures_active = focused
            && !catch_up.flies(Instant::now())
            && !home.searching
            && !home.editing
            && s.offer_sheet.is_none()
            && renaming.is_none()
            && whats_new_screen.is_none()
            && !grid.moving()
            && drag.is_none()
            && pull.is_none();
        sync_sound_watch(&sound_watch, pictures_active, &s.apps, &s.running);
        let need_paced = focused
            && ((pull.is_some() && (pull_needs_draw || pull.as_ref().is_some_and(|p| p.gliding() && !p.held())))
                || grid.moving()
                || (home.editing && renaming.is_none() && !board.rests(&home))
                || home.bins.moving()
                || drag_was_scroll.is_some()
                || landing.is_some()
                || press.as_ref().is_some_and(|p| p.moving())
                || (home.searching && pull.is_none() && home.field.moving())
                || renaming.as_ref().is_some_and(|r| r.moving() || r.field.moving())
                || whats_new_screen.as_ref().is_some_and(|wn| wn.animating(Instant::now())));
        let timeout = if need_paced {
            let now = Instant::now();
            let deadline = *frame_due_at.get_or_insert_with(|| now + screen.vsync_due().unwrap_or_else(violet::frame::due));
            deadline.saturating_duration_since(now)
        } else {
            frame_due_at = None;
            if focused && whats_new_screen.is_some() && !violet::faceplate::look().settings.is("reduce", "on") {
                Duration::from_millis(120)
            } else if focused && (drag.is_some() || on_keys || polling || catch_up.waits() || !ahead_done || wants_edit || knows.is_some()) {
                // a finger down (a long press is told by the time), an answer from the status
                // worker awaited, search's picture still drawn ahead a strip a frame: a frame of
                // the panel at a time
                DISPLAY_PERIOD
            } else if focused {
                // at rest: until the next frame of a film in sight, the next level of a sound,
                // the next poll, or what is waited for; nothing at sixty a second (diag-perf
                // perf-10: it woke sixty times a second to look at its pictures, and eight while
                // the agent spoke, so the films and the tiles moving with a sound stepped)
                let now = Instant::now();
                // (the pictures are looked at only on Home itself: not under search or edit mode, where a
                // film or a sound woke Home for nothing)
                let film = pictures_active.then(|| home.next_film(&s, boot_at.elapsed().as_secs_f64() * 1000.0)).flatten().map(|ms| Duration::from_secs_f64(ms.max(0.0) / 1000.0 + 0.0005));
                let sounding = pictures_active && s.apps.iter().any(|a| tells(&a.name) && s.running.contains(&a.path()));
                let sound = sounding.then(|| (last_sound + SOUND_PERIOD).saturating_duration_since(now));
                let agent_poll = (last_agent + agent_period(&s)).saturating_duration_since(now);
                let status_poll = (last_status + STATUS_PERIOD).saturating_duration_since(now);
                let open = pending_open.as_ref().map(|o| o.1.saturating_duration_since(now));
                let film = if missed.any() && pictures_active { Some(DISPLAY_PERIOD) } else { film };
                // (while a window goes home over it Home asks nothing: what is due then waits, and Home sleeps. It looked again at once, a thousand times a second for all of that way)
                let polls = Some(agent_poll.min(status_poll)).filter(|_| !catch_up.flies(now));
                #[cfg(test)]
                phone::nothing_comes(film.is_none() && sound.is_none() && open.is_none() && !catch_up.flies(now));
                [film, sound, polls, open, Some(Duration::from_secs(1))].into_iter().flatten().min().unwrap_or(DISPLAY_PERIOD)
            } else {
                Duration::from_secs(1)
            }
        };
        let timeout = home.keyboard.next_tick().filter(|_| home.searching).map_or(timeout, |at| timeout.min(at.saturating_duration_since(Instant::now())));
        let timeout = if home.searching && pull.is_none() { timeout.min(home.field.wait()) } else { timeout };
        let timeout = renaming.as_ref().filter(|r| !r.moving()).map_or(timeout, |r| timeout.min(r.field.wait()));
        let timeout = renaming.as_ref().and_then(|r| r.keyboard.next_tick()).map_or(timeout, |at| timeout.min(at.saturating_duration_since(Instant::now())));
        let at_rest = !need_paced && drag.is_none() && press.is_none() && pull.is_none() && renaming.is_none()
            && !home.searching && pending_open.is_none() && s.offer_sheet.is_none() && whats_new_screen.is_none()
            && !wants_edit && !home.editing;
        let timeout = throws.due(&home.layout, focused, Instant::now()).map_or(timeout, |due| timeout.min(due));
        let timeout = catch_up.due_in(at_rest, Instant::now()).map_or(timeout, |due| timeout.min(due));
        if search_wanted.is_some_and(|since| home.editing || home.searching || since.elapsed() > Duration::from_secs(2)) {
            search_wanted = None;
        }
        // (its picture is drawn meanwhile, or it would hold the first frame of it: pull.rs `made`)
        let still = focused && at_rest && landing.is_none() && !catch_up.flies(Instant::now());
        if search_wanted.is_some() && pull.is_none() && pull::made(&mut home, &s, &fonts, still) && still {
            search_wanted = None;
            pull.insert(begin_pull(&mut c, &mut home, &s, &fonts)).under_the_edge();
            home.searching = true;
            pull_needs_draw = true;
            continue;
        }
        let timeout = if search_wanted.is_some() || gives_back { timeout.min(DISPLAY_PERIOD) } else { timeout };
        // (what came while something went into the trash, or before moving has begun, is looked at after that)
        let goes = wants_edit || (home.editing && board.ending());
        if deferred_event.is_none() && !goes {
            deferred_event = owed.pop_front();
        }
        // Paint the latest finger position. Keep the release, next press or
        // lifecycle event in order, even when several moves arrive during a draw.
        #[cfg(test)]
        phone::waits_for(!need_paced && timeout > DISPLAY_PERIOD && catch_up.due_in(at_rest, Instant::now()).is_none() && search_wanted.is_none());
        let mut event = deferred_event.take().map_or_else(|| events.recv_timeout(timeout), Ok);
        #[cfg(test)]
        phone::waits_for(false);
        turn = Some(Instant::now());
        let timed_out = matches!(event, Err(mpsc::RecvTimeoutError::Timeout));
        // what changed while Home was behind: asked for, heard, and, if something did, taken over as
        // Home's coming to the front (since.rs); only when no touch is waiting
        let mut news: Option<since::Answer> = None;
        if !timed_out {
            catch_up.disturbed();
        } else if focused {
            let now = Instant::now();
            if let Some(no) = catch_up.ask(at_rest, now) {
                looker.ask(no, now, since::Has {
                    layout: home.layout.clone(),
                    installed: installed.clone(),
                    tiles: s.apps.clone(),
                    visit,
                    update: s.update.clone(),
                    offer: s.mac_offer.clone(),
                    build: s.build.clone(),
                    look: violet::faceplate::look::number(),
                    snappy: pull::snappy(),
                });
                catch_up.worked(now.elapsed());
            }
            if let Some(line) = looker.said().and_then(|a| catch_up.answered(a, Instant::now())) {
                println!("{line}");
                fetch_again(&mut last_fetch, &glance);
            }
            news = catch_up.take(at_rest, Instant::now());
            if news.is_some() {
                event = Ok(violet::Event { t_us: 0, kind: violet::device::LIFECYCLE, code: 0, x: 0, y: 0, value: violet::device::FOCUS_GAINED });
            }
        }
        // (the apps changed while one of them goes: Home drawn whole under it would cut that short)
        if matches!(&event, Ok(e) if e.kind == violet::device::LIFECYCLE && matches!(e.value, violet::device::APPS_CHANGED | violet::device::CONFIG_CHANGED)) && goes {
            owed.extend(event.ok());
            continue;
        }
        // Home shown anew while a tile still takes its landing: it is whole at once (a finger
        // on the glass lets it finish; it ends when the tiles move under the finger)
        if matches!(&event, Ok(e) if e.focus_gained()) {
            if let Some(l) = landing.take() {
                let r = l.rect;
                stage.keep(l.into_canvas());
                home.draw(&mut c, &fonts, &s, r);
                show(&mut c, &mut screen, r, &home, &s);
            }
        }
        if matches!(&event, Ok(e) if e.kind == TOUCH_MOVE) && (drag.as_ref().is_some_and(|d| d.moved) || edge.is_some()) && !on_keys && renaming.is_none() && whats_new_screen.is_none() {
            while let Ok(next) = events.try_recv() {
                if next.kind != TOUCH_MOVE {
                    deferred_event = Some(next);
                    break;
                }
                if let (Ok(prev), Some(d)) = (&event, drag.as_mut()) {
                    let t = stamp(prev);
                    d.trail.push(prev.x, prev.y, t);
                    if !home.searching && d.search_pull.is_none() {
                        grid.sample(prev.y as f32 / violet::faceplate::SCALE, t);
                    }
                }
                event = Ok(next);
            }
        }
        // (whether Home comes to the front as it stands in its surface, with nothing over it that has to
        // go; the page of what is new and the sheet of an offer stay)
        let still = matches!(&event, Ok(e) if e.focus_gained())
            && !home.searching && !home.editing && !owe_draw && !install_arrival_pending
            && renaming.is_none() && pull.is_none() && s.pressed.is_none()
            && home.scroll == bento::snap_within(home.scroll, home.max_scroll_for(&s))
            && layout_matches_canvas(&home, &s)
            && !std::path::Path::new(violet::faceplate::OPEN_REQUEST).exists();
        match event {
            // in front again as it was: a finger comes first, and what changed meanwhile later (since.rs)
            Ok(e) if e.focus_gained() && news.is_none() && catch_up.shown(e.code, still, Instant::now()) => {
                if e.code != since::CatchUp::LANDED {
                    println!("home: shown{}", if e.code == since::CatchUp::FLIES { ", a window on its way" } else { "" });
                    // (a poll from before Home was left is older than what it has; the next is due: the
                    // lamp of what was opened)
                    apps_epoch = apps_epoch.wrapping_add(1);
                    last_status = Instant::now() - STATUS_PERIOD;
                    ahead = true;
                }
                focused = true;
                home.shown(boot_at.elapsed().as_secs_f64() * 1000.0);
                // the tile a window has just gone into catches it (press.rs)
                if e.code == since::CatchUp::LANDED && still && press.is_none() && landing.is_none() && !grid.moving() && !violet::faceplate::look().settings.is("reduce", "on") {
                    // (that one alone: had the tiles moved on meanwhile, another one would give way)
                    let into = |&i: &usize| home.tile_rect(i).is_some_and(|r| ((r.x0 + r.x1) / 2 - e.x).abs() <= 2 && ((r.y0 + r.y1) / 2 - e.y).abs() <= 2);
                    if let Some(i) = (0..s.apps.len()).find(into) {
                        press = press::Press::caught(&home, &s, i, &mut stage);
                    }
                }
            }
            // something lies over Home, which goes at once; or something is `news`, and is taken over
            Ok(e) if e.focus_gained() => {
                let shown_began = Instant::now();
                let was_searching = home.searching;
                let was_editing = home.editing;
                let was_snap = HomeVisualSnapshot::of(&home, &s);
                let was_scroll = home.scroll;
                let was_build = s.build.clone();
                let was_update = s.update.clone();
                let was_mac_offer = s.mac_offer.clone();
                let was_grid_y = bento::grid_y();
                let was_had_overlay = renaming.is_some()
                    || s.offer_sheet.is_some()
                    || pull.is_some()
                    || s.pressed.is_some()
                    || press.is_some()
                    || owe_draw
                    || whats_new_screen.is_some();
                focused = true;
                ahead = true;
                owe_draw = false;
                apps_epoch = apps_epoch.wrapping_add(1);
                let mut look_changed = false;
                // (whether a card over the tiles came or went: they stand under it)
                let mut cards_moved = false;
                match news.as_ref().map(|n| &n.found) {
                    None => {
                        println!("home: shown");
                        home.shown(boot_at.elapsed().as_secs_f64() * 1000.0);
                        visit = visit.wrapping_add(1);
                        last_status = Instant::now() - Duration::from_secs(2);
                        pull = None;
                        s.pressed = None;
                        drag = None;
                        renaming = None;
                        rename_keys = false;
                        on_keys = false;
                        home.searching = false;
                        home.query.clear();
                        home.field.clear();
                        home.notes = Default::default();
                        let _ = std::fs::remove_file(note_search::REQUEST);
                        home.editing = false;
                        // (an application installed in edit mode, or under a finger, arrives now)
                        if std::mem::take(&mut deferred_layout_reload) {
                            install_arrival_pending |= record_home_installations(&mut home.layout, &installed);
                        }
                    }
                    Some(found) => {
                        look_changed = violet::faceplate::look::number() != Some(found.look) && violet::faceplate::refresh();
                        home.index = violet::faceplate::look().is("home", "index");
                        pull::spring(found.snappy);
                        home.editing = found.edit;
                        if home.editing {
                            let _ = violet::sys("set home.edit off");
                        }
                        if let Some(kept) = &found.layout {
                            home.layout.take(kept);
                        }
                        deferred_layout_reload = false;
                        if let Some(id) = &found.dismissed {
                            let _ = std::fs::remove_file(since::DISMISSED);
                            if matches!(id.as_str(), "weather" | "browser" | "camera" | "messages" | "calendar") {
                                home.layout.hidden.insert(format!("{}{id}", edit::SUGGEST));
                                if let Err(err) = home.layout.save() {
                                    println!("home: layout save: {err}");
                                }
                            }
                        }
                        installed = ui::apps(&found.catalogue);
                        // (9 Dec) the build on Home as it is now
                        cards_moved |= take_update(&mut home, &mut s, found.update.clone());
                        let next_offer = filter_dismissed_offer(found.offer.clone(), &mut dismissed_offer);
                        cards_moved |= take_mac_offer(&mut home, &mut s, next_offer);
                        cards_moved |= take_build(&mut home, &mut s, found.build.clone(), boot_at);
                        // the games their owner put on Home in the Arcade (or took off) since
                        home.layout.games = found.games.clone();
                        if found.layout.is_none() {
                            install_arrival_pending |= record_installations(&mut home.layout, &installed, found.mirrored);
                        }
                        if let Some(id) = found.restore.as_deref() {
                            let previous = home.layout.clone();
                            home.layout.put_on(id);
                            if games::is_game(id) {
                                home.layout.games = games::with(&home.layout.games, id, true);
                            }
                            match home.layout.save() {
                                Ok(()) => {
                                    if !games::is_game(id) || games::write(&home.layout.games) {
                                        let _ = violet::sys("set home.restore -");
                                    }
                                }
                                Err(err) => {
                                    home.layout = previous;
                                    println!("home: restore save: {err}");
                                }
                            }
                        }
                        if let Some(wants) = &found.wants {
                            let _ = std::fs::remove_file(edit::WANTS);
                            if home.layout.wanted(wants) {
                                if let Err(err) = home.layout.save() {
                                    println!("home: layout save: {err}");
                                }
                            }
                        }
                    }
                }
                if install_arrival_pending {
                    home.scroll = 0.0;
                    grid.set(0.0);
                }
                s.apps = shown_once(&mut home, &s, &installed, visit);
                if let Some(n) = &news {
                    // (the names given here (rename.rs) or in My Violet)
                    home.layout.names = n.found.names_of(&s.apps);
                    home.layout.publish_names();
                    // (Home has been in front for a moment: a finger is on its way to what stood there)
                    if cards_moved || was_snap.apps != s.apps {
                        slid = Some(Instant::now());
                    }
                }
                if was_snap.differs_from(&home, &s, look_changed) {
                    // (every tile's own picture is kept with what it shows, bento.rs `TileKey`: only another
                    // look makes all of them new. For one tile more they were all drawn again, 110 ms)
                    if look_changed {
                        home.clear_tile_cache();
                    }
                    pull::forget();
                }
                if was_snap.apps != s.apps {
                    art.prepare(&fonts, &s.apps);
                }
                wants_edit = false;
                board.forget();
                drop_press(&mut press, &mut stage);
                // (9 Dec, the owner: closing an app whose tile is low on Home "glitches, it tries to
                // bring Home back") arranging clamps to the scroll Home has without the first run at
                // its foot: scrolled down to a low tile, above the first run's words, Home jumped up by
                // their room as the window came into the tile, and the tile went under them. Home
                // keeps where it was, within the scroll it really has (the first run's room too).
                let kept = home.scroll;
                home.arrange_for(&s.apps, &s);
                home.scroll = bento::snap_within(kept, home.max_scroll_for(&s));
                let grid_y_changed = (was_grid_y - bento::grid_y()).abs() > 0.5 || cards_moved;
                let layout_changed = was_snap.differs_from(&home, &s, look_changed)
                    || was_snap.cells != home.cells
                    || was_scroll != home.scroll
                    || grid_y_changed
                    || !layout_matches_canvas(&home, &s);
                // (the runtime reads the tiles' corner for the next opening from the list too:
                // told in the look Home is shown in now; skip write when nothing moved since FOCUS_LOST)
                if layout_changed || was_editing || was_searching {
                    land::publish(&home, &s);
                }
                let open_request = violet::faceplate::OPEN_REQUEST;
                if let Ok(name) = std::fs::read_to_string(open_request) {
                    if std::fs::remove_file(open_request).is_ok() {
                        let catalogue = catalogue();
                        let listed = catalogue.lines().filter_map(|line| line.split_once('\t')).any(|(id, _)| id == name);
                        if (listed || name == "agent") && name != "home" && !name.is_empty()
                            && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')) {
                            let answer = violet::sys(&format!("open /apps/{name}"));
                            if answer == "ok" { continue; }
                            let title = s.apps.iter().find(|a| a.name == name).map_or_else(|| name.clone(), called);
                            wont_open(&name, &title, &answer);
                        }
                    }
                }
                let visual_changed = layout_changed
                    || was_searching
                    || was_editing
                    || was_had_overlay
                    || was_build != s.build
                    || was_update != s.update
                    || was_mac_offer != s.mac_offer
                    || (cfg!(not(target_env = "musl"))
                        && glance.as_ref().and_then(|g| g.now()).map(|t| (t.day, t.hour, t.minute)) != shown_tick);
                if home.editing {
                    // (Home shown so that its tiles can be moved, from Settings)
                    s.now = glance.as_ref().and_then(|g| g.now());
                    unblur(&mut c);
                    home.editing = false;
                    wants_edit = true;
                } else {
                    // (the window let go is still on its way into its tile over Home; skip the
                    // 50-85 ms full-screen redraw when Home's surface is already up to date)
                    if visual_changed {
                        draw_settled(&mut c, &mut s, &home, &glance, &mut screen, &mut stage);
                    }
                    if std::mem::take(&mut install_arrival_pending) {
                        landing = land::Landing::install_arrival_in(&home, &s, &mut stage);
                    }
                }
                if news.as_ref().is_some_and(|n| n.found.whats_new) && whats_new::consume_reopen_request() {
                    if let Some(notes) = whats_new::load_notes() {
                        let now = Instant::now();
                        whats_new_screen = Some(whats_new::Screen::open(notes, None, now));
                        let all = c.bounds();
                        home.draw(&mut c, &fonts, &s, all);
                        if let Some(wn) = whats_new_screen.as_ref() {
                            wn.draw(&mut c, &home.fonts, now);
                        }
                        show(&mut c, &mut screen, all, &home, &s);
                    }
                }
                catch_up.worked(shown_began.elapsed());
                if let Some(n) = &news {
                    println!("{}", catch_up.line(n, Instant::now()));
                    fetch_again(&mut last_fetch, &glance);
                }
            }
            Ok(e) if e.kind == violet::device::LIFECYCLE && e.value == violet::device::FOCUS_LOST => {
                focused = false;
                violet::frame::end_movement();
                catch_up.gone();
                // (the tiles stand still, and what lies in the trash cannot be had back any more: app_remove.rs)
                let was_editing = std::mem::take(&mut home.editing);
                let at_the_foot = home.bins.shown();
                wants_edit = false;
                throws.left();
                board.forget();
                home.bins.gone();
                if was_editing {
                    home.arrange_for(&s.apps, &s);
                }
                home.keyboard.cancel_emoji_touch();
                pending_open = None;
                // (Home stands at rest in its surface, which the runtime shows round what is opening
                // now, and again when that goes home or the screen comes on: without the
                // sheet or the half open search that lay over it, what waits at the foot, or
                // the mark of a new application that has just been opened; a tile still taking its
                // landing or press is whole again, it stayed there smaller and sampled between its
                // pixels, a soft square among the tiles; and the agent's key is not as large as under
                // the finger that opened her. A list that still runs, or is held, stands where it is)
                if !home.searching && !home.editing {
                    home.scroll = bento::snap_within(home.scroll, home.max_scroll_for(&s));
                    grid.set(home.scroll);
                    coast.0 = 0;
                }
                let as_it_was = pull.is_none() && renaming.is_none() && s.pressed.is_none() && !owe_draw
                    && !was_editing && !at_the_foot && layout_matches_canvas(&home, &s);
                pull = None;
                drag = None;
                drag_was_scroll = None;
                frame_due_at = None;
                renaming = None;
                rename_keys = false;
                s.pressed = None;
                let mut redo: Vec<Rect> = home.key_motion.rest().then(|| home.key_row(&s)).flatten().into_iter().collect();
                if let Some(l) = landing.take() {
                    redo.push(l.rect);
                    stage.keep(l.into_canvas());
                }
                if let Some(p) = press.take() {
                    redo.push(p.rect);
                    stage.keep(p.into_canvas());
                }
                if !as_it_was && !home.searching && !home.editing {
                    owe_draw = false;
                    draw_settled(&mut c, &mut s, &home, &glance, &mut screen, &mut stage);
                    println!("home: left, drawn at rest");
                } else {
                    // (and it is handed over, though something else is in front by now: what the runtime was given last lies over what it
                    // reads here while a window moves, stage.rs `Parts`. It was not told: the tile came back pressed, all of it or
                    // what no picture had been drawn over since)
                    for r in redo {
                        let mut apart = stage.screen();
                        land::draw_apart(&mut c, &mut apart, r, |cv, r| home.draw(cv, &fonts, &s, r));
                        stage.keep_screen(apart);
                        show(&mut c, &mut screen, r, &home, &s);
                    }
                }
                // something came in front: the runtime is told where every tile stands now, so
                // that whatever it is goes back into its own tile as Home shows it (land.rs)
                land::publish(&home, &s);
            }
            // memory is low and Home is behind: the canvases made ahead for edit mode are let
            // go (made again, one a frame, once Home is at rest in front)
            Ok(e) if e.kind == violet::device::LIFECYCLE && e.value == violet::device::SEARCH => search_wanted = Some(Instant::now()),
            Ok(e) if e.low_memory() => {
                home.clear_tile_cache();
                if !home.editing {
                    board.forget();
                    while board.gives_back() {}
                    stage = stage::Stage::default();
                    ahead = false;
                }
            }
            // (24 Dec) answered at the phone's top edge: what the OS Store changed is taken back, or put back
            Ok(e) if e.kind == violet::device::TOP => {
                for (key, what) in violet::top::answers() {
                    // Done
                    if key == "edit" {
                        if home.editing && matches!(what.as_str(), "tap" | "key") {
                            board.does(board::Out::Ends, &mut home, &mut s, &mut throws, &installed, visit, Instant::now());
                        }
                        continue;
                    }
                    // what the OS Store put on, or lets somebody try, goes again or stays. Other signs: Home stands in them at once, in front or
                    // behind
                    if let Some(signs) = worn.answered(&key, &what) {
                        if signs {
                            home.clear_tile_cache();
                            pull::forget();
                            art.prepare(&fonts, &s.apps);
                            drop_landing(&mut landing, &mut stage);
                            land::publish(&home, &s);
                            if home.editing || home.searching || renaming.is_some() || whats_new_screen.is_some() {
                                board.renew(None);
                                owe_draw = true;
                            } else {
                                draw_settled(&mut c, &mut s, &home, &glance, &mut screen, &mut stage);
                            }
                        }
                        continue;
                    }
                    // an update of Violet: as if its card on Home had been touched
                    if key == "update" && matches!(what.as_str(), "yes" | "key") {
                        match s.update {
                            Some(update_card::Banner::Ready(_)) => {
                                if violet::sys("power reboot") != "ok" && violet::sys("power off") != "ok" {
                                    let _ = violet::sys("set ui.settings updates");
                                    let _ = violet::sys("open /apps/settings");
                                }
                            }
                            Some(update_card::Banner::Available(v) | update_card::Banner::Failed(v)) if !s.mac_offer.as_ref().is_some_and(|o| o.holds_the_slot()) && hand::here(hand::Card::Update) => {
                                update_card::start_in_place_update(v);
                                if take_update(&mut home, &mut s, Some(update_card::Banner::Starting(v))) {
                                    board.page_changed();
                                    drop_landing(&mut landing, &mut stage);
                                    land::publish(&home, &s);
                                }
                                if focused {
                                    draw(&mut c, &mut s, &home, &glance, &mut screen);
                                }
                            }
                            _ => {}
                        }
                        continue;
                    }
                    // a system from the Mac: what its card's keys did
                    if key == "offer" {
                        match (s.mac_offer.as_ref().map(|o| o.state), what.as_str()) {
                            (Some(mac_offer::OfferState::Restart), "yes") => restart(),
                            (Some(mac_offer::OfferState::Trying(true)), "key") if hand::here(hand::Card::Mac) => ask_display(mac_offer::Act::Keep, s.mac_offer.as_ref()),
                            (Some(mac_offer::OfferState::Unreachable), "key") if violet::previous::can_back() => {
                                if hand::here(hand::Card::Mac) {
                                    ask_display(mac_offer::Act::GoBack, None);
                                }
                            }
                            (Some(mac_offer::OfferState::Unreachable), "key") => {
                                let _ = violet::sys("set ui.settings updates");
                                let _ = violet::sys("open /apps/settings");
                            }
                            (Some(mac_offer::OfferState::Failed), "key") => {
                                if !hand::wanted(hand::Card::Mac, &send_agent_cmd(&mut cmd_seq, "offer_accept")) {
                                    if let Some(o) = s.mac_offer.clone() {
                                        take_mac_offer(&mut home, &mut s, Some(o.accept(false)));
                                    }
                                }
                            }
                            _ => {}
                        }
                        continue;
                    }
                    if key != "changed" || !matches!(what.as_str(), "key" | "tap") {
                        continue;
                    }
                    let without = at_the_edge.as_ref().is_some_and(|c| c.without);
                    if without {
                        changed::lead();
                    } else if what == "key" {
                        println!("home: undo what the OS Store changed");
                        if changed::undo() {
                            ask_display(mac_offer::Act::GoBack, None);
                        } else {
                            violet::top::say("changed", &violet::top::Say::word("Going back", violet::top::With::Dots));
                        }
                    }
                    if without && what == "key" {
                        opens("osstore", "OS Store", "open /apps/osstore");
                    }
                }
            }
            // (another application changed the look: the same, so that Home stands in it before it is seen again)
            Ok(e) if e.kind == violet::device::LIFECYCLE && matches!(e.value, violet::device::APPS_CHANGED | violet::device::CONFIG_CHANGED) => {
                edit::invalidate_image_apps();
                apps_epoch = apps_epoch.wrapping_add(1);
                let mut look_changed = violet::faceplate::refresh();
                // (the OS Store may have left word: something is on now, or is to be tried)
                if e.value == violet::device::CONFIG_CHANGED {
                    look_changed |= worn.hear();
                }
                home.index = violet::faceplate::look().is("home", "index");
                let prev_snap = HomeVisualSnapshot::of(&home, &s);
                let (prev_mac_offer, prev_build) = (s.mac_offer.clone(), s.build.clone());
                let mut layout_externally_updated = false;
                if !should_defer_layout_reload(home.editing, drag.is_some()) {
                    let (loaded, external) = edit::Layout::load_checking_external();
                    home.layout = loaded;
                    layout_externally_updated = external;
                    deferred_layout_reload = false;
                } else {
                    deferred_layout_reload = true;
                }
                installed = ui::apps(&catalogue());
                // (9 Dec) an app installed: the build/offer on Home goes as the app arrives, read now
                // rather than at the next poll (the tiles would jump up under the landing)
                let next_offer = filter_dismissed_offer(mac_offer::Offer::read(), &mut dismissed_offer);
                let build = violet::faceplate::building::read();
                has_come(&mut home, &mut s, build.as_ref(), &installed);
                let moved = take_mac_offer(&mut home, &mut s, next_offer) | take_build(&mut home, &mut s, build, boot_at);
                if !deferred_layout_reload && !layout_externally_updated {
                    install_arrival_pending |= record_home_installations(&mut home.layout, &installed);
                }
                if install_arrival_pending && !home.editing && !home.searching && drag.is_none() {
                    home.scroll = 0.0;
                    grid.set(0.0);
                }
                s.apps = shown_once(&mut home, &s, &installed, visit);
                if moved || prev_snap.apps != s.apps {
                    slid = Some(Instant::now());
                }
                // a finger already down holds the app it came down on, not the place it had
                s.pressed = s.pressed.and_then(|i| still_the_tile(i, &prev_snap.apps, &s.apps));
                if let Some(d) = drag.as_mut() {
                    d.tile = d.tile.and_then(|i| still_the_tile(i, &prev_snap.apps, &s.apps));
                    d.tap = d.tap.and_then(|i| still_the_tile(i, &prev_snap.apps, &s.apps));
                }
                home.layout.read_names(s.apps.iter().map(|a| a.name.as_str()));
                let visual_differs = prev_snap.differs_from(&home, &s, look_changed)
                    || moved
                    || prev_mac_offer != s.mac_offer
                    || prev_build != s.build;
                if visual_differs {
                    home.clear_tile_cache();
                    pull::forget();
                    art.prepare(&fonts, &s.apps);
                    home.arrange_for(&s.apps, &s);
                    drop_landing(&mut landing, &mut stage);
                    land::publish(&home, &s);
                    if !home.editing {
                        board.forget();
                    }
                    if home.editing {
                        if look_changed {
                            board.renew(None);
                        }
                        board.changes(&mut home, &s, Instant::now());
                    } else if !home.searching
                        && pull.is_none()
                        && renaming.is_none()
                        && whats_new_screen.is_none()
                    {
                        owe_draw = false;
                        draw_settled(&mut c, &mut s, &home, &glance, &mut screen, &mut stage);
                        if focused && drag.is_none() && std::mem::take(&mut install_arrival_pending) {
                            landing = land::Landing::install_arrival_in(&home, &s, &mut stage);
                        }
                    } else {
                        owe_draw = true;
                    }
                }
            }
            // the Rename sheet: its keyboard, Save and Cancel (nothing while it rises or falls)
            Ok(e) if renaming.is_some() && (matches!(e.kind, TOUCH_DOWN | TOUCH_MOVE | TOUCH_UP) || violet::keyboard::from_event(&e).is_some()) => {
                let Some(r) = renaming.as_mut() else { continue };
                if r.moving() || r.closing {
                    rename_keys = false;
                    continue;
                }
                let mut keys = Vec::new();
                let mut area = Rect::new(0, 0, 0, 0);
                let mut done = rename::Done::Nothing;
                let name = if rename_keys || !matches!(e.kind, TOUCH_DOWN | TOUCH_MOVE | TOUCH_UP) { None } else { r.name_has(e.kind, e.x, e.y) };
                match e.kind {
                    _ if name.is_some() => area = name.unwrap_or(area),
                    TOUCH_DOWN if r.on_keys(e.y) => {
                        rename_keys = true;
                        keys = r.keyboard.touch(TOUCH_DOWN, e.x, e.y, &r.field.before(&r.text).to_string());
                        area = r.keyboard_area();
                    }
                    TOUCH_DOWN => {
                        r.pressed = r.hit(e.x, e.y);
                        area = rename::Rename::keys_area();
                    }
                    TOUCH_MOVE | TOUCH_UP if rename_keys => {
                        keys = r.keyboard.touch(e.kind, e.x, e.y, &r.field.before(&r.text).to_string());
                        if !keys.is_empty() || !r.keyboard.keys_are_drawn() {
                            area = r.keyboard_area();
                        }
                        rename_keys = e.kind != TOUCH_UP;
                    }
                    TOUCH_MOVE => {
                        if r.pressed.is_some() && r.hit(e.x, e.y) != r.pressed {
                            r.pressed = None;
                            area = rename::Rename::keys_area();
                        }
                    }
                    TOUCH_UP => {
                        if let Some(h) = r.pressed.take().filter(|h| r.hit(e.x, e.y) == Some(*h)) {
                            violet::haptic("tick");
                            done = if h == rename::Hit::Save { rename::Done::Saved } else { rename::Done::Cancelled };
                        }
                        area = rename::Rename::keys_area();
                    }
                    _ => {
                        if let Some(k) = violet::keyboard::from_event(&e) {
                            keys.push(k);
                        }
                    }
                }
                if !keys.is_empty() {
                    let (changed, d) = r.typed(keys);
                    if changed {
                        area = area.union(rename::Rename::field_area());
                    }
                    if d != rename::Done::Nothing {
                        done = d;
                    }
                }
                match done {
                    rename::Done::Nothing => {
                        if !area.is_empty() {
                            r.draw(&mut c, &home.fonts, &fonts, area);
                            show(&mut c, &mut screen, area, &home, &s);
                        }
                    }
                    rename::Done::Saved | rename::Done::Cancelled => {
                        if done == rename::Done::Saved {
                            home.layout.rename(&r.id, &r.text, &r.title);
                            if let Err(err) = home.layout.save() { println!("home: layout save: {err}") }
                            violet::haptic("commit");
                            // (Home under it with the new name on its tile)
                            if home.editing {
                                board.renew(Some(&r.id));
                                while board.prepare(&home, &s, false) {}
                                board.draw(&mut r.under, &mut home, &s, &fonts);
                                home.bins.lay(&mut r.under);
                            } else if let Some(t) = s.apps.iter().position(|a| a.name == r.id).and_then(|i| home.tile_rect(i)) {
                                home.draw(&mut r.under, &fonts, &s, t);
                            }
                        }
                        r.close();
                        rename_keys = false;
                    }
                }
            }
            Ok(e) if whats_new_screen.is_some() && matches!(e.kind, TOUCH_DOWN | TOUCH_MOVE | TOUCH_UP) => {
                let now = Instant::now();
                let mut redraw_wn = false;
                if let Some(wn) = whats_new_screen.as_mut() {
                    if wn.closing_at.is_none() {
                        let kr = whats_new::key_rect();
                        match e.kind {
                            TOUCH_DOWN => {
                                if kr.contains(e.x, e.y) {
                                    wn.pressed_key = true;
                                    redraw_wn = true;
                                } else if e.y >= violet::H as i32 - 140 {
                                    wn.swipe_start_y = Some(e.y);
                                }
                            }
                            TOUCH_MOVE => {
                                if wn.pressed_key && !kr.contains(e.x, e.y) {
                                    wn.pressed_key = false;
                                    redraw_wn = true;
                                } else if let Some(sy) = wn.swipe_start_y {
                                    if sy - e.y >= 60 {
                                        wn.swipe_start_y = None;
                                        violet::haptic("tick");
                                        wn.dismiss(now);
                                        redraw_wn = true;
                                    }
                                }
                            }
                            TOUCH_UP => {
                                wn.swipe_start_y = None;
                                if wn.pressed_key {
                                    wn.pressed_key = false;
                                    if kr.contains(e.x, e.y) {
                                        violet::haptic("tick");
                                        wn.dismiss(now);
                                    }
                                    redraw_wn = true;
                                }
                            }
                            _ => {}
                        }
                    }
                }
                if redraw_wn {
                    let all = c.bounds();
                    if whats_new_screen.as_ref().is_some_and(|wn| wn.offset_y(now) > 0.0) {
                        home.draw(&mut c, &fonts, &s, all);
                    }
                    if let Some(wn) = whats_new_screen.as_ref() {
                        wn.draw(&mut c, &home.fonts, now);
                    }
                    show(&mut c, &mut screen, all, &home, &s);
                }
            }
            Ok(e) if s.offer_sheet.is_some() && matches!(e.kind, TOUCH_DOWN | TOUCH_MOVE | TOUCH_UP) => {
                match e.kind {
                    TOUCH_DOWN => {
                        if let Some(sh) = s.offer_sheet.as_mut() {
                            sh.pressed = sh.hit(e.x, e.y);
                            if sh.pressed.is_some() {
                                violet::haptic("press");
                            }
                        }
                        draw(&mut c, &mut s, &home, &glance, &mut screen);
                    }
                    TOUCH_MOVE => {
                        if let Some(sh) = s.offer_sheet.as_mut() {
                            if sh.pressed.is_some() && sh.hit(e.x, e.y) != sh.pressed {
                                sh.pressed = None;
                                draw(&mut c, &mut s, &home, &glance, &mut screen);
                            }
                        }
                    }
                    TOUCH_UP => {
                        let action = s.offer_sheet.as_mut().and_then(|sh| {
                            let p = sh.pressed.take();
                            p.filter(|_| sh.hit(e.x, e.y) == p).map(|p| sh.act(p))
                        });
                        match action {
                            Some(act @ (mac_offer::Act::GoBack | mac_offer::Act::Keep)) => {
                                violet::haptic("commit");
                                s.offer_sheet = None;
                                if hand::here(hand::Card::Mac) {
                                    ask_display(act, s.mac_offer.as_ref());
                                }
                            }
                            Some(mac_offer::Act::Settings) => {
                                violet::haptic("commit");
                                s.offer_sheet = None;
                                let _ = violet::sys("set ui.settings updates");
                                let _ = violet::sys("open /apps/settings");
                            }
                            Some(mac_offer::Act::Restart) => {
                                violet::haptic("commit");
                                s.offer_sheet = None;
                                // (the keys of one sheet say the same; a computer may restart the phone anyway)
                                if hand::here(hand::Card::Mac) {
                                    println!("home: the system being tried is left -> power reboot");
                                    restart();
                                }
                            }
                            Some(act @ (mac_offer::Act::Install | mac_offer::Act::Try)) => {
                                violet::haptic("commit");
                                let as_try = act == mac_offer::Act::Try;
                                let cmd = if as_try { "offer_try" } else { "offer_accept" };
                                println!("home: personal OS offer confirmed -> {cmd}");
                                let by_hand = !hand::wanted(hand::Card::Mac, &send_agent_cmd(&mut cmd_seq, cmd));
                                s.offer_sheet = None;
                                if let Some(o) = s.mac_offer.clone().filter(|_| by_hand) {
                                    if take_mac_offer(&mut home, &mut s, Some(o.accept(as_try))) {
                                        board.page_changed();
                                        drop_landing(&mut landing, &mut stage);
                                        land::publish(&home, &s);
                                    }
                                }
                            }
                            Some(mac_offer::Act::Stay) => {
                                violet::haptic("tick");
                                println!("home: the Mac's system is kept");
                                if let Some(o) = &s.mac_offer {
                                    dismissed_offer = Some((o.offer_id.clone(), o.title.clone(), Instant::now()));
                                }
                                send_agent_cmd(&mut cmd_seq, "offer_dismiss");
                                if take_mac_offer(&mut home, &mut s, None) {
                                    board.page_changed();
                                    drop_landing(&mut landing, &mut stage);
                                    land::publish(&home, &s);
                                }
                            }
                            Some(mac_offer::Act::Close) => {
                                violet::haptic("tick");
                                s.offer_sheet = None;
                            }
                            None => {}
                        }
                        draw(&mut c, &mut s, &home, &glance, &mut screen);
                    }
                    _ => {}
                }
            }
            // the tiles can be moved, or something lies in the trash and is touched (board.rs)
            // (each of several fingers: only while the tiles are moved, for two of them move Home then)
            Ok(e) if matches!(e.kind, MT_DOWN | MT_MOVE | MT_UP) && (!home.editing || renaming.is_some() || whats_new_screen.is_some() || s.offer_sheet.is_some()) => {}
            Ok(e) if matches!(e.kind, TOUCH_DOWN | TOUCH_MOVE | TOUCH_UP | MT_DOWN | MT_MOVE | MT_UP)
                && (home.editing || (e.kind == TOUCH_DOWN && pull.is_none() && home.bins.has && home.bins.touched(e.x as f32 / violet::faceplate::SCALE, e.y as f32 / violet::faceplate::SCALE).is_some())) =>
            {
                let now = Instant::now();
                if !home.editing {
                    unblur(&mut c);
                    s.pressed = None;
                    home.editing = true;
                    board.begins(&mut home, &s, true);
                }
                // (a finger that is not at the foot is Home's, once that is over)
                if board.ending() && !board.has_finger(&home, &e) {
                    owed.push_back(e);
                    continue;
                }
                let did = if matches!(e.kind, MT_DOWN | MT_MOVE | MT_UP) { board.fingers(&e, stamp(&e), &mut home, &s, now) } else { board.touch(e.kind, (e.x, e.y), stamp(&e), &mut home, &mut s, now) };
                let Some(out) = did else { continue };
                match &out {
                    board::Out::Source(name) => hold::to_the_store(name),
                    board::Out::Mod(name) => {
                        let title = s.apps.iter().find(|a| a.name == *name).map_or_else(|| name.clone(), called);
                        if let Err(e) = open_agent_draft_from(&hold::wish(&title), None) {
                            wont_open("agent", "Violet", &e.to_string());
                        }
                    }
                    _ => {}
                }
                if let Some(name) = board.does(out, &mut home, &mut s, &mut throws, &installed, visit, now) {
                    violet::haptic("tick");
                    renaming = Some(names(&name, &s, &c, &mut stage, now));
                }
            }
            // the words of the search, and what is taken of them: a finger there is theirs, and Home lets go of it
            Ok(e) if matches!(e.kind, TOUCH_DOWN | TOUCH_MOVE | TOUCH_UP) && home.searching && pull.is_none() && !on_keys && edge.is_none() && home.words_have(e.kind, e.x, e.y) => {
                drag = None;
                s.pressed = None;
                if home.put {
                    typed(&mut home, &s, Vec::new(), &mut c, &fonts, &mut screen, None);
                }
            }
            // Searching, a swipe up from the bottom edge closes the search and goes back to the
            // tiles, as a tap beside the field does. A tap there, or a slide sideways or down,
            // is the keyboard's (space, 123, search are in that strip), from where it began.
            // (one that is handed on as the keyboard's, because a menu of it stands, comes from further down than there is glass)
            Ok(e) if e.kind == TOUCH_DOWN && home.searching && (violet::H as i32 - violet::faceplate::px(34.0)..violet::H as i32).contains(&e.y) => {
                edge = Some((e.x, e.y, false));
            }
            Ok(e) if edge.is_some() && e.kind != TOUCH_DOWN => 'edge_arm: {
                let Some((ox, oy, closed)) = edge else { break 'edge_arm };
                if closed {
                    if e.kind == TOUCH_UP {
                        edge = None;
                    }
                    break 'edge_arm;
                }
                let (dx, dy) = (e.x - ox, e.y - oy);
                let slop = violet::faceplate::px(violet::faceplate::tokens::gesture::SLOP);
                if -dy > slop && -dy > dx.abs() {
                    close_search(&mut pull, &mut c, &mut home, &s, &fonts);
                    pull_needs_draw = true;
                    edge = if e.kind == TOUCH_UP { None } else { Some((ox, oy, true)) };
                    break 'edge_arm;
                }
                if e.kind == TOUCH_MOVE && dx * dx + dy * dy < slop * slop {
                    break 'edge_arm;
                }
                edge = None;
                on_keys = e.kind != TOUCH_UP;
                let kb = pull.as_ref().map_or(0, |p| p.kb_shift());
                let mut keys = home.keyboard.touch(TOUCH_DOWN, ox, oy - kb, &home.before());
                keys.extend(home.keyboard.touch(e.kind, e.x, e.y - kb, &home.before()));
                pull_needs_draw |= typed(&mut home, &s, keys, &mut c, &fonts, &mut screen, pull.as_mut());
            }
            Ok(e) if e.kind == TOUCH_DOWN => 'down_arm: {
                // (the keyboard still rising with search is touched where it is drawn)
                let kb = pull.as_ref().map_or(0, |p| p.kb_shift());
                if home.searching && e.y >= violet::keyboard::TOP + kb {
                    // a touch that begins on the keyboard is the keyboard's until it lifts
                    on_keys = true;
                    let keys = home.keyboard.touch(TOUCH_DOWN, e.x, e.y - kb, &home.before());
                    pull_needs_draw |= typed(&mut home, &s, keys, &mut c, &fonts, &mut screen, pull.as_mut());
                    break 'down_arm;
                }
                // tiles still moving are caught where they are: that touch presses nothing
                let now = Instant::now();
                if let Some(was) = drag_was_scroll.take() {
                    showed_frame |= scroll_tiles(&mut c, &home, &s, &fonts, &mut screen, was, (&mut press, &mut landing, &mut given_up, &mut stage));
                    frame_due_at = None;
                }
                led_to_top = false;
                grid.resize(grid_view(), home.max_scroll_for(&s));
                if !grid.moving() {
                    grid.set(home.scroll);
                }
                let caught = !home.searching
                    && grid.down(e.y as f32 / violet::faceplate::SCALE, violet::faceplate::scroll::stamp(e.t_us, now), now);
                if caught {
                    home.scroll = grid.shown().max(0.0);
                }
                // a pull (or search's stretch) still moving by itself is caught where it is
                // drawn, the moment the finger lands, as a list is: the finger leads it from
                // there with no slop (round 4; it went on under a finger already down, and
                // jumped once the slop was crossed). One on its way open is search's stretch.
                let mut held: Option<bool> = None;
                if let Some(p) = pull.as_mut() {
                    let (y, t) = (e.y as f32 / violet::faceplate::SCALE, stamp(&e));
                    if p.stretching() {
                        if p.take_hold(y, t, now) {
                            held = Some(true);
                        }
                    } else if home.searching && p.target == Some(1.) && p.moving_by_itself() {
                        p.catch_open(y, t);
                        held = Some(true);
                    } else if p.take_hold(y, t, now) {
                        held = Some(false);
                    }
                }
                let tile = home.hit_with(&s, e.x, e.y).filter(|&i| i < s.apps.len());
                // (in search a drag either way stretches the field and what was found; on Home
                // a drag down pulls search, unless Home is scrolled or was caught coasting)
                drag = Some(Drag { began: Instant::now(), tap: None, tile, start_x: e.x, start_y: e.y, start_scroll: home.scroll,
                    search_pull: held.map(|_| 0.0),
                    search_pull_blocked: held.is_none() && (home.scroll > 0. || caught),
                    stretch: held == Some(true),
                    trail: trail::Trail::new(e.x, e.y, stamp(&e)), moved: caught || held.is_some() });
                // (search still opening or closing: the touch presses nothing, as a touch that
                // catches a coasting list; drawing the tile pressed at rest over the moving frame
                // was a flash)
                if caught || pull.is_some() { s.pressed = None; break 'down_arm; }
                s.pressed = home.hit_with(&s, e.x, e.y).filter(|&i| home.searching || !slid_under(i, slid, unsheeted, Instant::now()));
                if let Some(app) = s.pressed.and_then(|i| s.apps.get(i)) {
                    home.touched = Some((app.name.clone(), boot_at.elapsed().as_secs_f64() * 1000.0));
                }
                // (9 Dec) the agent's key (or the bar's microphone) pressed: it grows as the
                // island does under a finger and settles back when it is let go (key.rs `pulse_at`)
                if let Some(l) = home.key_layout(&s).filter(|_| matches!(s.pressed, Some(ui::AGENT_KEY) | Some(ui::AGENT_MIC))) {
                    let (part, width) = if s.pressed == Some(ui::AGENT_MIC) { (key::Press::Mic, l.mic.map_or(40.0, |m| m.2)) } else { (key::Press::Key, l.key.2) };
                    home.key_motion.press(part, width, violet::frame::time());
                }
                if let Some(i) = s.pressed.filter(|&i| i < s.apps.len() && !home.searching) {
                    // pressed: the tile goes down on the press spring (press.rs); a tile still
                    // taking its landing hands over its size and the way it is going
                    // (as does the same tile still coming back from a tap a moment ago; another
                    // one still coming back is whole at once, a few hundredths of its size)
                    let again = match press.take() {
                        Some(p) if p.name == s.apps[i].name => {
                            let sz = p.size();
                            stage.keep(p.into_canvas());
                            Some(sz)
                        }
                        Some(p) => {
                            let r = p.rect;
                            stage.keep(p.into_canvas());
                            home.draw(&mut c, &fonts, &s, r);
                            show(&mut c, &mut screen, r, &home, &s);
                            None
                        }
                        None => None,
                    };
                    let (from, speed) = match landing.take_if(|l| l.name == s.apps[i].name) {
                        Some(l) => {
                            let now = violet::frame::time();
                            let out = (l.scale(now), l.rate(now));
                            stage.keep(l.into_canvas());
                            out
                        }
                        None => again.unwrap_or((1.0, 0.0)),
                    };
                    press = press::Press::start_in(&home, &s, i, from, speed, &mut stage);
                    if let Some(p) = press.as_mut() {
                        let r = p.rect;
                        p.frame(&mut c, violet::frame::time());
                        over_key(&mut c, &home, &s, r);
                        show(&mut c, &mut screen, r, &home, &s);
                        showed_frame = true;
                    }
                } else if let Some(r) = s.pressed.and_then(|i| home.tile_rect(i)).filter(|_| !home.searching) {
                    home.draw(&mut c, &fonts, &s, r);
                    show(&mut c, &mut screen, r, &home, &s);
                }
            }
            Ok(e) if e.kind == TOUCH_MOVE && on_keys => {
                let kb = pull.as_ref().map_or(0, |p| p.kb_shift());
                let keys = home.keyboard.touch(TOUCH_MOVE, e.x, e.y - kb, &home.before());
                pull_needs_draw |= typed(&mut home, &s, keys, &mut c, &fonts, &mut screen, pull.as_mut());
            }
            Ok(e) if e.kind == TOUCH_UP && on_keys => {
                on_keys = false;
                let kb = pull.as_ref().map_or(0, |p| p.kb_shift());
                let keys = home.keyboard.touch(TOUCH_UP, e.x, e.y - kb, &home.before());
                pull_needs_draw |= typed(&mut home, &s, keys, &mut c, &fonts, &mut screen, pull.as_mut());
            }
            // (the swipe back leaves search as it leaves every page)
            Ok(e) if e.kind == TOUCH_MOVE && home.searching && drag.as_ref().is_some_and(|d| {
                let far = |to: i32, from: i32| (to - from) as f32 / violet::faceplate::SCALE;
                !d.stretch && d.search_pull.is_none() && pull::swiped_back(d.start_x as f32 / violet::faceplate::SCALE, far(e.x, d.start_x), far(e.y, d.start_y))
            }) => {
                (drag, s.pressed) = (None, None);
                close_search(&mut pull, &mut c, &mut home, &s, &fonts);
                pull_needs_draw = true;
            }
            Ok(e) if e.kind == TOUCH_MOVE => {
                if let Some(d) = &mut drag {
                    let dx = (e.x - d.start_x) as f32 / violet::faceplate::SCALE;
                    let dy = (e.y - d.start_y) as f32 / violet::faceplate::SCALE;
                    d.trail.push(e.x, e.y, stamp(&e));
                    let mut unpressed: Option<usize> = None;
                    if !d.moved && dx.abs().max(dy.abs()) >= violet::faceplate::tokens::gesture::SLOP {
                        d.moved = true;
                        // (a tile still on its way is whole as the tiles move under the finger, `all_at_rest`; if they stay
                        // where they are, a press the finger has slid off comes back up on its spring, below)
                        unpressed = s.pressed.take();
                        given_up = unpressed.or(given_up);
                        d.tap = None;
                    }
                    // os/shell.js uses vertical slop of ten logical pixels for pull-to-search.
                    const SEARCH_SLOP: f32 = 10.;
                    if d.search_pull.is_none() && !d.search_pull_blocked && dx.hypot(dy) >= SEARCH_SLOP {
                        if home.searching && dy.abs() >= dx.abs() {
                            // in search, up or down: the field and what was found stretch
                            // (round 4), from where the finger is (the slop is not a jump)
                            d.search_pull = Some(0.0);
                            d.stretch = true;
                        } else if !home.searching && dy >= 0. && dy.abs() >= dx.abs() {
                            if edge_takes(d.start_y) {
                                d.search_pull_blocked = true;
                            } else {
                                d.search_pull = Some(dy.min(SEARCH_SLOP));
                            }
                        } else {
                            d.search_pull_blocked = true;
                        }
                    }
                    if d.stretch {
                        s.pressed = None;
                        let (y, t) = (e.y as f32 / violet::faceplate::SCALE, stamp(&e));
                        words_go(&pull, &mut c, &home, &s, &fonts);
                        let p = pull.get_or_insert_with(|| {
                            unblur(&mut c);
                            pull::Pull::stretch(&mut home, &s, &fonts, &c, y, t)
                        });
                        if !p.stretching() {
                            // (search still opening, or its keyboard still rising: caught as it is)
                            p.catch_open(y, t);
                        }
                        p.stretch_to(y, t);
                        pull_needs_draw = true;
                    } else if let Some(slop) = d.search_pull {
                        s.pressed = None;
                        if grid.offset() != home.scroll {
                            grid.set(home.scroll);
                        }
                        let p = pull.get_or_insert_with(|| {
                            unblur(&mut c);
                            all_at_rest(&mut c, &home, &s, &fonts, (&mut press, &mut landing, &mut given_up, &mut stage));
                            begin_pull(&mut c, &mut home, &s, &fonts)
                        });
                        p.follow(dy - slop);
                        pull_needs_draw = true;
                    } else if !home.searching && dy.abs() >= dx.abs() && dy != 0. {
                        let was = home.scroll;
                        // one to one with the finger; past the foot it gives; the top is a stop
                        grid.moved(e.y as f32 / violet::faceplate::SCALE, stamp(&e));
                        home.scroll = grid.shown().max(0.0);
                        gives_up(home.scroll != was, &mut s, d, &mut given_up);
                        // reached the top and still pulling down: the same drag becomes the pull to
                        // search, from where the finger is (the owner, 3 December: "when I reach the
                        // top and keep pulling, the home screen should stretch with my finger and
                        // reveal the search bar as part of the same continuous gesture"). A drag
                        // that began scrolled, or caught the tiles coasting, was barred from the
                        // pull and stopped dead at the top.
                        // (or the last frame had them there already: it looks a little ahead of the touches)
                        let reached = was > 0.0 || led_to_top;
                        led_to_top &= home.scroll <= 0.0;
                        if home.scroll <= 0.0 && reached && dy > 0. && d.search_pull.is_none() {
                            led_to_top = false;
                            // the finger's travel past the top, exactly as the tiles' physics has
                            // it (the slop it took out included): the pull starts there, no jump
                            let past = grid.past_start();
                            grid.set(0.0);
                            let was = drag_was_scroll.take().unwrap_or(was);
                            showed_frame |= scroll_tiles(&mut c, &home, &s, &fonts, &mut screen, was, (&mut press, &mut landing, &mut given_up, &mut stage));
                            frame_due_at = None;
                            if edge_takes(e.y - violet::faceplate::px(past)) {
                                d.search_pull_blocked = true;
                                continue;
                            }
                            d.search_pull = Some(dy - past);
                            d.search_pull_blocked = false;
                            if pull.is_none() {
                                pull = Some(begin_pull(&mut c, &mut home, &s, &fonts));
                            }
                            if let Some(p) = pull.as_mut() {
                                p.follow(past);
                            }
                            pull_needs_draw = true;
                        } else {
                            // Coalesce 120 Hz TOUCH_MOVE drags to the panel's VSync grid without
                            // calling `frame::due()` twice across iterations without a present: the
                            // next frame that is due moves the tiles, below, to where the finger was
                            // at its own moment (scroll.rs `step`)
                            drag_was_scroll.get_or_insert(was);
                            frame_due_at.get_or_insert_with(|| Instant::now() + screen.vsync_due().unwrap_or_else(violet::frame::due));
                        }
                    } else {
                        grid.sample(e.y as f32 / violet::faceplate::SCALE, stamp(&e));
                    }
                    // a press the finger slid off without scrolling (sideways): it comes back up
                    if unpressed.is_some() {
                        if let Some(r) = unpressed.and_then(|i| home.tile_rect(i)).filter(|_| d.search_pull.is_none() && home.scroll == d.start_scroll && !home.searching) {
                            given_up = None;
                            match press.as_mut().filter(|p| p.rect == r) {
                                // (from where it is, with the speed it has: no snap to full size)
                                Some(p) => p.release(&home, &s),
                                None => {
                                    home.draw(&mut c, &fonts, &s, r);
                                    show(&mut c, &mut screen, r, &home, &s);
                                }
                            }
                        }
                    }
                }
            }
            Ok(e) if e.kind == TOUCH_UP => 'up_arm: {
                // (where the tiles are on the glass)
                let drawn = drag_was_scroll.take().unwrap_or(home.scroll);
                // (9 Dec) a press of the agent's key ends: its pulse settles back from where it is
                home.key_motion.lift(violet::frame::time());
                if let Some(d) = drag.as_ref() {
                    // let go: the tiles go on with the finger's speed (not when it pulled search)
                    let now = Instant::now();
                    if d.moved && d.search_pull.is_none() && !home.searching {
                        grid.up(violet::faceplate::scroll::stamp(e.t_us, now), now);
                        // (thrown, from the frame they were seen in last; else they are where it left them)
                        home.scroll = if grid.moving() { drawn } else { grid.shown().max(0.0) };
                    } else {
                        grid.set(home.scroll);
                    }
                }
                if home.scroll != drawn {
                    showed_frame |= scroll_tiles(&mut c, &home, &s, &fonts, &mut screen, drawn, (&mut press, &mut landing, &mut given_up, &mut stage));
                    frame_due_at = None;
                }
                if let Some(mut d) = drag.take() {
                    if d.stretch {
                        // search's stretch let go: it comes back on the lists' physics with the
                        // finger's speed; search stays open
                        if let Some(p) = pull.as_mut() {
                            p.stretch_up(stamp(&e), Instant::now());
                            pull_needs_draw = true;
                        }
                        s.pressed = None;
                        break 'up_arm;
                    }
                    if let Some(p) = pull.as_mut().filter(|p| p.target.is_none()) {
                        if d.search_pull.is_some() {
                            // (the speed by the touch's own times: the pull's frames wait for the
                            // panel, so the times the events were handled lag in bunches)
                            p.release(d.trail.release(e.x, e.y, stamp(&e)).1);
                            home.searching = p.target == Some(1.);
                            if !home.searching { home.query.clear(); home.field.clear(); }
                            pull_needs_draw = true;
                            break 'up_arm;
                        }
                        pull = None;
                        s.pressed = home.hit_with(&s, d.start_x, d.start_y);
                        draw(&mut c,&mut s,&home,&glance,&mut screen);
                    }
                    if d.moved { s.pressed = None; break 'up_arm; }
                    s.pressed = s.pressed.or(d.tap);
                }
                let up = home.hit_with(&s, e.x, e.y);
                let pressed = s.pressed.take();
                // a pressed tile let go comes back up on the press spring, from where it is,
                // in its own tones at once (press.rs) — except on a direct non-searching app
                // tile launch, where `open` immediately triggers FOCUS_LOST and we defer
                // `p.release()` to the `answer != "ok"` error path so pre-open latency is zero.
                let pressed_name = pressed.and_then(|i| s.apps.get(i)).map(|a| a.name.clone());
                let defer_press_release = should_defer_press_release(home.searching, pressed, up, &s.apps);
                let mut released = false;
                if !defer_press_release {
                    if let Some(p) = press.as_mut().filter(|p| p.down && pressed_name.as_deref() == Some(p.name.as_str())) {
                        p.release(&home, &s);
                        released = true;
                    }
                }
                if pressed != up && !released {
                    if let Some(rect) = pressed.and_then(|i| home.tile_rect(i)) {
                        home.draw(&mut c, &fonts, &s, rect);
                        show(&mut c, &mut screen, rect, &home, &s);
                    }
                }
                if home.searching && pressed.is_none() && up.is_none() {
                    // (beside what was taken: that is let go of, and search stays)
                    if home.let_go { break 'up_arm; }
                    close_search(&mut pull, &mut c, &mut home, &s, &fonts);
                    pull_needs_draw = true;
                    break 'up_arm;
                }
                if let Some(i) = pressed.filter(|&i| up == Some(i)) {
                    if i == bento::CLEAR {
                        home.query.clear();
                        home.field.clear();
                        home.searching = true;
                        draw(&mut c, &mut s, &home, &glance, &mut screen);
                        break 'up_arm;
                    }
                    if i == bento::SEARCH {
                        if !home.searching {
                            unblur(&mut c);
                            all_at_rest(&mut c, &home, &s, &fonts, (&mut press, &mut landing, &mut given_up, &mut stage));
                            let p = pull.get_or_insert_with(|| begin_pull(&mut c, &mut home, &s, &fonts));
                            p.settle(true,0.);
                            home.searching = true;
                            pull_needs_draw = true;
                            break 'up_arm;
                        }
                        home.searching = true;
                        draw(&mut c, &mut s, &home, &glance, &mut screen);
                        break 'up_arm;
                    }
                    if let Some(r) = home.tile_rect(i).filter(|_| !home.searching && !released && !defer_press_release) {
                        home.draw(&mut c, &fonts, &s, r);
                        show(&mut c, &mut screen, r, &home, &s);
                    }
                    if let Some(w) = violet::top::wish(&home.query, true).filter(|_| i == bento::ASK) {
                        start_wish(w);
                        home.wished = true;
                        break 'up_arm;
                    }
                    if i == bento::ASK {
                        if let Err(e) = open_agent_draft_from(&home.query, Some(home.ask_key(&s.apps))) { wont_open("agent", "Violet", &e.to_string()); }
                        break 'up_arm;
                    }
                    if i == ui::SETUP {
                        violet::haptic("tick");
                        let path = match s.setup {
                            ui::Setup::Wifi => {
                                let _ = violet::sys("set ui.settings wifi");
                                "/apps/settings"
                            }
                            _ => {
                                // (9 Dec, os/pairsheet.js) in Studio the agent pairs in a card over
                                // Home: Home leaves the picture it shows (its key at rest) for the
                                // agent to draw the card over (violet::faceplate::under)
                                if violet::faceplate::studio::on() {
                                    s.pressed = None;
                                    draw(&mut c, &mut s, &home, &glance, &mut screen);
                                    if violet::faceplate::under::leave(&c) {
                                        let _ = violet::sys(&format!("set {} {}", violet::faceplate::under::HINT, violet::faceplate::under::SHEET));
                                    }
                                }
                                "/apps/agent"
                            }
                        };
                        println!("home: setup {:?} -> {path}", s.setup);
                        let (id, title) = if path == "/apps/agent" { ("agent", "Violet") } else { ("settings", "Settings") };
                        opens(id, title, &format!("open {path}"));
                        break 'up_arm;
                    }
                    if i == ui::LOCK {
                        println!("home: lock -> {}", violet::sys("lock").trim());
                        break 'up_arm;
                    }
                    // Compact Studio update card: two-tap in-place flow right on Home
                    // (Tap 1 on Available -> downloads & verifies in place on Home;
                    //  Tap 2 on Ready -> warm-reboots cleanly into the staged A/B slot)
                    if i == ui::UPDATE {
                        violet::haptic("tick");
                        match s.update {
                            Some(update_card::Banner::Ready(_)) => {
                                println!("home: update ready -> power reboot");
                                if violet::sys("power reboot") != "ok" && violet::sys("power off") != "ok" {
                                    let _ = violet::sys("set ui.settings updates");
                                    let _ = violet::sys("open /apps/settings");
                                }
                            }
                            Some(update_card::Banner::Available(_) | update_card::Banner::Failed(_)) if s.mac_offer.as_ref().is_some_and(|o| o.holds_the_slot()) => {
                                // both would write the same boot slot; the card says what it waits for
                                println!("home: update waits for the Mac's system");
                                s.pressed = None;
                                draw(&mut c, &mut s, &home, &glance, &mut screen);
                            }
                            Some(update_card::Banner::Available(v)) | Some(update_card::Banner::Failed(v)) => {
                                // (asked now: the feed is fetched first, and that takes its time)
                                if !hand::here(hand::Card::Update) {
                                    s.pressed = None;
                                    draw(&mut c, &mut s, &home, &glance, &mut screen);
                                    break 'up_arm;
                                }
                                println!("home: update available -> starting in-place OTA v{v}");
                                update_card::start_in_place_update(v);
                                if take_update(&mut home, &mut s, Some(update_card::Banner::Starting(v))) {
                                    board.page_changed();
                                    drop_landing(&mut landing, &mut stage);
                                    land::publish(&home, &s);
                                }
                                s.pressed = None;
                                draw(&mut c, &mut s, &home, &glance, &mut screen);
                            }
                            _ => {
                                // Downloading or verifying in place: stay right on Home.
                            }
                        }
                        break 'up_arm;
                    }
                    // Personal "From your Mac" staged offer card (`mac_offer.rs`)
                    if i == ui::MAC_OFFER_DISMISS && s.mac_offer.as_ref().is_some_and(|o| o.keeps()) {
                        violet::haptic("commit");
                        if hand::here(hand::Card::Mac) {
                            ask_display(mac_offer::Act::Keep, s.mac_offer.as_ref());
                        }
                        s.pressed = None;
                        draw(&mut c, &mut s, &home, &glance, &mut screen);
                        break 'up_arm;
                    }
                    // (a card without its × is all card)
                    if i == ui::MAC_OFFER_DISMISS && s.mac_offer.as_ref().is_none_or(|o| o.dismissible()) {
                        violet::haptic("tick");
                        println!("home: mac_offer dismissed");
                        if let Some(o) = &s.mac_offer {
                            dismissed_offer = Some((o.offer_id.clone(), o.title.clone(), Instant::now()));
                        }
                        send_agent_cmd(&mut cmd_seq, "offer_dismiss");
                        if take_mac_offer(&mut home, &mut s, None) {
                            board.page_changed();
                            drop_landing(&mut landing, &mut stage);
                            land::publish(&home, &s);
                        }
                        s.pressed = None;
                        draw(&mut c, &mut s, &home, &glance, &mut screen);
                        break 'up_arm;
                    }
                    if matches!(i, ui::MAC_OFFER | ui::MAC_OFFER_DISMISS) {
                        violet::haptic("tick");
                        if let Some(offer) = s.mac_offer.clone() {
                            match offer.tap() {
                                mac_offer::Tap::Accept => {
                                    println!("home: mac_offer {:?} accepted inline -> offer_accept", offer.kind);
                                    if !hand::wanted(hand::Card::Mac, &send_agent_cmd(&mut cmd_seq, "offer_accept"))
                                        && take_mac_offer(&mut home, &mut s, Some(offer.accept(false)))
                                    {
                                        board.page_changed();
                                        drop_landing(&mut landing, &mut stage);
                                        land::publish(&home, &s);
                                    }
                                }
                                mac_offer::Tap::Sheet => {
                                    let can_back = offer.state == mac_offer::OfferState::Unreachable && violet::previous::can_back();
                                    s.offer_sheet = Some(mac_offer::ConfirmSheet::new(offer, can_back));
                                }
                                mac_offer::Tap::Restart => {
                                    println!("home: the Mac's system is ready -> power reboot");
                                    restart();
                                }
                                mac_offer::Tap::Nothing => {}
                            }
                            s.pressed = None;
                            draw(&mut c, &mut s, &home, &glance, &mut screen);
                        }
                        break 'up_arm;
                    }
                    // (9 Dec) the build on Home opens the agent (os/shell.js: haptic tick, os.agent.open)
                    if i == ui::BUILD {
                        violet::haptic("tick");
                        println!("home: build -> agent");
                        // (to the page of what is being built, not to the one Violet was on)
                        let _ = violet::sys("set ui.agent work");
                        opens("agent", "Violet", &violet_out_of(home.tile_rect(i)));
                        break 'up_arm;
                    }
                    // (9 Dec) the agent's key at Home's foot opens the agent (os/agentkey.js: haptic
                    // commit) out of the key itself: the runtime grows the agent's app from the
                    // key's box as an app grows out of its tile (os/agentkey.js handOver, the
                    // island launching its app)
                    if i == ui::AGENT_KEY {
                        violet::haptic("commit");
                        println!("home: agent key -> agent");
                        let from = home.key_layout(&s).map(|l| key::grown(&l, &home.key_motion, violet::frame::time()));
                        opens("agent", "Violet", &violet_out_of(from));
                        break 'up_arm;
                    }
                    // what the OS Store changed: Undo goes back, the rest of the capsule opens the store
                    if i == ui::CHANGED || i == ui::CHANGED_UNDO {
                        violet::haptic("tick");
                        let without = s.changed.as_mut().filter(|c| c.without);
                        if without.is_none() && i == ui::CHANGED_UNDO {
                            if s.changed.as_ref().is_some_and(|c| !c.undoing) {
                                println!("home: undo what the OS Store changed");
                                if changed::undo() {
                                    ask_display(mac_offer::Act::GoBack, None);
                                } else if let Some(c) = s.changed.as_mut() {
                                    c.undoing = true;
                                }
                            }
                        } else {
                            // (what the new Violet is without is put back on the store's page Installed)
                            if let Some(c) = without {
                                changed::lead();
                                c.done();
                            }
                            opens("osstore", "OS Store", "open /apps/osstore");
                        }
                        break 'up_arm;
                    }
                    // the bar's microphone talks at once (unpaired, the agent's page asks to pair)
                    if i == ui::AGENT_MIC {
                        violet::haptic("commit");
                        match s.agent.phase {
                            ui::AgentPhase::Idle if !s.agent.paired && !s.shield.linked => {
                                let _ = violet::sys("open /apps/agent");
                            }
                            ui::AgentPhase::Idle | ui::AgentPhase::Muted => {
                                send_agent_cmd(&mut cmd_seq, "talk");
                                s.agent.phase = ui::AgentPhase::Connecting;
                            }
                            ui::AgentPhase::Speaking => {
                                send_agent_cmd(&mut cmd_seq, "barge");
                                s.agent.phase = ui::AgentPhase::Listening;
                            }
                            ui::AgentPhase::Listening | ui::AgentPhase::Connecting => {
                                send_agent_cmd(&mut cmd_seq, "end");
                                s.agent.phase = ui::AgentPhase::Idle;
                            }
                        }
                        let r = key::area();
                        home.draw(&mut c, &fonts, &s, r);
                        show(&mut c, &mut screen, r, &home, &s);
                        break 'up_arm;
                    }
                    if i == ui::MIC {
                        match s.agent.phase {
                            ui::AgentPhase::Idle => {
                                if !s.agent.paired && !s.shield.linked {
                                    let _ = violet::sys("open /apps/agent");
                                } else {
                                    send_agent_cmd(&mut cmd_seq, "talk");
                                    s.agent.phase = ui::AgentPhase::Connecting;
                                    let r = bento::mic();
                                    home.draw(&mut c, &fonts, &s, r);
                                    show(&mut c, &mut screen, r, &home, &s);
                                }
                            }
                            ui::AgentPhase::Listening => {
                                send_agent_cmd(&mut cmd_seq, "mute");
                                s.agent.phase = ui::AgentPhase::Muted;
                                let r = bento::mic();
                                home.draw(&mut c, &fonts, &s, r);
                                show(&mut c, &mut screen, r, &home, &s);
                            }
                            ui::AgentPhase::Muted => {
                                send_agent_cmd(&mut cmd_seq, "talk");
                                s.agent.phase = ui::AgentPhase::Listening;
                                let r = bento::mic();
                                home.draw(&mut c, &fonts, &s, r);
                                show(&mut c, &mut screen, r, &home, &s);
                            }
                            ui::AgentPhase::Speaking => {
                                send_agent_cmd(&mut cmd_seq, "barge");
                                s.agent.phase = ui::AgentPhase::Listening;
                                let r = bento::mic();
                                home.draw(&mut c, &fonts, &s, r);
                                show(&mut c, &mut screen, r, &home, &s);
                            }
                            ui::AgentPhase::Connecting => {
                                send_agent_cmd(&mut cmd_seq, "end");
                                s.agent.phase = ui::AgentPhase::Idle;
                                let r = bento::mic();
                                home.draw(&mut c, &fonts, &s, r);
                                show(&mut c, &mut screen, r, &home, &s);
                            }
                        }
                        break 'up_arm;
                    }
                    if i == ui::MIC_END {
                        send_agent_cmd(&mut cmd_seq, "end");
                        s.agent.phase = ui::AgentPhase::Idle;
                        s.agent.line.clear();
                        let r = bento::mic();
                        home.draw(&mut c, &fonts, &s, r);
                        show(&mut c, &mut screen, r, &home, &s);
                        break 'up_arm;
                    }
                    if i == ui::MIC_OPEN {
                        let _ = violet::sys("open /apps/agent");
                        break 'up_arm;
                    }
                    // (os/shell.js open(); the Community tile too, which opens its page in the Store)
                    if s.apps.get(i).is_some_and(edit::is_suggestion) {
                        violet::haptic("press");
                        let _ = s.apps.get(i).is_some_and(edit::open_suggestion);
                        break 'up_arm;
                    }
                    if home.searching {
                        let Some(target) = search::Target::resolve(&s.apps, &home.notes, i) else { break 'up_arm; };
                        violet::haptic("press");
                        close_search(&mut pull, &mut c, &mut home, &s, &fonts);
                        pull_needs_draw = true;
                        pending_open = Some((target, Instant::now() + Duration::from_millis(240)));
                        break 'up_arm;
                    }
                    let (name, path) = match s.apps.get(i) {
                        Some(a) => (a.name.clone(), a.path()),
                        None => ("settings".to_string(), "/apps/settings".to_string()),
                    };
                    println!("home: opening {}", name);
                    let title = s.apps.get(i).map_or_else(|| "Settings".into(), called);
                    if let Err(answer) = launch_app_tile_with(
                        &mut home,
                        &s,
                        &mut press,
                        i,
                        &name,
                        &path,
                        &mut violet::sys,
                        &mut violet::haptic,
                    ) {
                        wont_open(&name, &title, &answer);
                    }
                }
            }
            Ok(e) if home.searching && violet::keyboard::from_event(&e).is_some() => {
                let key = violet::keyboard::from_event(&e).unwrap();
                pull_needs_draw |= typed(&mut home, &s, vec![key], &mut c, &fonts, &mut screen, pull.as_mut());
            }
            Ok(_) | Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => return,
        }
        if !should_defer_layout_reload(home.editing, drag.is_some())
            && std::mem::take(&mut deferred_layout_reload)
        {
            if reload_layout_into_home(&mut home, &mut s, &installed, visit, &mut art, &fonts, &mut landing, &mut stage) {
                if !home.searching
                    && renaming.is_none()
                    && whats_new_screen.is_none()
                    && !grid.moving()
                    && pull.is_none()
                {
                    owe_draw = false;
                    draw_settled(&mut c, &mut s, &home, &glance, &mut screen, &mut stage);
                    showed_frame = true;
                } else {
                    owe_draw = true;
                }
            }
        }
        if pending_open.as_ref().is_some_and(|o| Instant::now() >= o.1) {
            let (target, _) = pending_open.take().unwrap();
            println!("home: opening {} (from search)", target.name);
            let origin = s.apps.iter().position(|a| a.name == target.name).and_then(|i| home.tile_rect(i));
            if open_found(&target, &s, origin) {
                home.layout.used(&target.name);
                home.layout.opened(&target.name);
            }
        }
        if std::mem::take(&mut home.wished) {
            close_search(&mut pull, &mut c, &mut home, &s, &fonts);
            pull_needs_draw = true;
        }
        let had_deadline = frame_due_at.is_some();
        let frame_due = focused && frame_due_at.is_none_or(|d| timed_out || Instant::now() >= d);
        // what lies over the foot of Home at rest comes up and goes down (whatever is shown then has it over it: `glaze`)
        let foot_moves = frame_due && !home.editing && home.bins.moving();
        if foot_moves {
            home.bins.step(violet::frame::time());
        }
        if focused {
            // Catalog and layout changes also affect the open drawer. Refresh the same
            // results that a tap or Return will use before taking the next input.
            if home.searching && std::mem::take(&mut owe_draw) {
                if let Some(p) = pull.as_mut() {
                    p.redraw_results(&mut home, &s, &fonts, pull::area());
                    pull_needs_draw = true;
                } else {
                    draw(&mut c, &mut s, &home, &glance, &mut screen);
                    showed_frame = true;
                }
            }
            if let Some(p) = pull.as_mut() {
                missed.passes(&mut home, &s, boot_at);
                // (`go` and the keyboard go on closing while a finger holds Home again)
                let settling = p.gliding();
                if frame_due && ((settling && !p.held()) || pull_needs_draw) {
                    pull_needs_draw = false;
                    frame_due_at = None;
                    let now = violet::frame::time();
                    let done = settling && p.step_at(now);
                    // (the frame at rest is drawn too: the last step's frame may stand a pixel
                    // short of it, and nothing draws Home again while search is open)
                    if !p.held() {
                        screen.begin_frame();
                    }
                    let drawing = Instant::now();
                    let r = p.draw(&mut c, &mut home, &s, &fonts);
                    let drawn = drawing.elapsed().as_secs_f32() * 1000.0;
                    show(&mut c, &mut screen, r, &home, &s);
                    showed_frame = true;
                    let ms = drawing.elapsed().as_secs_f32() * 1000.0;
                    pull_meter.0 += 1;
                    if pull_meter.0 == 1 {
                        pull_meter.1 = ms;
                    }
                    pull_meter.2 = pull_meter.2.max(ms);
                    pull_meter.3 = pull_meter.3.max(drawn);
                    pull_meter.4 = pull_meter.4.max(ms - drawn);
                    if done {
                        pull = None;
                        if owe_draw {
                            owe_draw = false;
                            draw(&mut c, &mut s, &home, &glance, &mut screen);
                        }
                        // its last frame is already Home at rest (or search without caret):
                        // no redundant post-close full redraw; in search, add the caret alone
                        if home.searching {
                            let r = home.draw_caret(&mut c);
                            show(&mut c, &mut screen, r, &home, &s);
                        }
                        // (drawn: composing the frames; shown: presenting them, the Open Runtime's
                        // copy into the back surface and the wait for the panel)
                        println!("home: pull {} frames, first {:.1} ms, longest {:.1} ms (drawn {:.1}, shown {:.1})", pull_meter.0, pull_meter.1, pull_meter.2, pull_meter.3, pull_meter.4);
                        pull_meter = (0, 0.0, 0.0, 0.0, 0.0);
                    }
                } else if frame_due && had_deadline && !showed_frame {
                    frame_due_at = None;
                    screen.skip_frame();
                }
                continue;
            }
        }
        pull_needs_draw = false;
        let frame_now = if frame_due { violet::frame::time() } else { Instant::now() };
        // the tiles go on: with a finger, to where that was at this frame's own moment, one frame after
        // another until it rests; or by themselves
        let led = grid.moving() && drag.is_some();
        if frame_due {
            frame_due_at = None;
            let was = drag_was_scroll.take();
            if led {
                let was = was.unwrap_or(home.scroll);
                grid.step(frame_now);
                home.scroll = grid.shown().max(0.0);
                led_to_top |= was > 0.0 && home.scroll <= 0.0;
                if let Some(d) = drag.as_mut() {
                    gives_up(home.scroll != was, &mut s, d, &mut given_up);
                }
                showed_frame |= scroll_tiles(&mut c, &home, &s, &fonts, &mut screen, was, (&mut press, &mut landing, &mut given_up, &mut stage));
            } else if let Some(was) = was {
                showed_frame |= scroll_tiles(&mut c, &home, &s, &fonts, &mut screen, was, (&mut press, &mut landing, &mut given_up, &mut stage));
            }
        }
        if frame_due && grid.moving() && drag.is_none() {
            let was = home.scroll;
            grid.step(frame_now);
            home.scroll = grid.shown().max(0.0);
            showed_frame |= scroll_tiles(&mut c, &home, &s, &fonts, &mut screen, was, (&mut press, &mut landing, &mut given_up, &mut stage));
            // the coast after the finger has gone, for the log: frames and how even
            let now = Instant::now();
            if coast.0 == 0 {
                coast.1 = now;
            } else {
                coast.3 = coast.3.max(now.duration_since(coast.2));
            }
            coast = (coast.0 + 1, coast.1, now, coast.3);
            if !grid.moving() {
                let (n, first, last, max) = coast;
                println!("home: coast {} frames, a frame every {:.1} ms, max {:.1} ms", n, last.duration_since(first).as_secs_f64() * 1000.0 / (n.max(2) - 1) as f64, max.as_secs_f64() * 1000.0);
                coast = (0, now, now, Duration::ZERO);
            }
        }
        while let Ok(result) = glances.try_recv() {
            match result {
                Ok(g) => {
                    println!("home: time for {}", g.city);
                    online = true;
                    glance = Some(g);
                }
                Err(e) => {
                    println!("home: time: {e}");
                    online = false;
                }
            }
            // Home only draws its own clock status on macOS; skip full redraw on handset.
            if cfg!(not(target_env = "musl")) {
                if focused && renaming.is_some() {
                    owe_draw = true;
                } else if focused {
                    draw(&mut c, &mut s, &home, &glance, &mut screen);
                }
            }
        }
        if !focused {
            continue;
        }
        // (whether the finger has let go and that waits unread, hold.rs; while something goes what waits is not taken out of its order: `owed` waits for it then. After a
        // turn that took long whoever reads the glass gets a moment to hand over what it has: with one core it may not have had any)
        let late = turn.is_some_and(|woke| woke.elapsed() >= Duration::from_millis(50));
        let mut let_go = || {
            let next = || if late { events.recv_timeout(Duration::from_millis(4)).ok() } else { events.try_recv().ok() };
            matches!(&deferred_event, Some(e) if e.kind == TOUCH_UP) || !goes && hold::let_go(&mut owed, next)
        };
        // (9 Dec) the agent's key held (interactions.agentKey.motion.hold): it talks at once, as
        // the bar's microphone does (unpaired, the agent's page asks to pair); let go, it opens
        // nothing more
        if s.pressed == Some(ui::AGENT_KEY) && home.key_motion.held(violet::frame::time()).is_some_and(|h| h >= key::HOLD) && drag.as_ref().is_none_or(|d| !d.moved) && !let_go() {
            s.pressed = None;
            violet::haptic("commit");
            println!("home: agent key held -> talk");
            match s.agent.phase {
                ui::AgentPhase::Idle if !s.agent.paired && !s.shield.linked => {
                    let _ = violet::sys("open /apps/agent");
                }
                ui::AgentPhase::Idle | ui::AgentPhase::Muted => {
                    send_agent_cmd(&mut cmd_seq, "talk");
                    s.agent.phase = ui::AgentPhase::Connecting;
                }
                _ => {}
            }
            home.key_motion.lift(violet::frame::time());
        }
        // a finger stays on a tile: what can be done with its app is asked beside all this, and the pictures of the tiles are made, one or two in every turn, so that nothing is left to do as it lifts (hold.rs)
        let on = drag.as_ref().filter(|d| !d.moved && !home.editing && !home.searching && renaming.is_none() && pull.is_none()).and_then(|d| Some((d.tile.filter(|&i| i < s.apps.len())?, d.began.elapsed())));
        if drag.is_none() && !home.editing {
            // (it was a tap, or it went on to something else)
            if knows.take().is_some() && !throws.keeps() {
                board.forget();
            }
        } else if on.is_some_and(|(_, held)| held >= hold::ASKS) {
            knows.get_or_insert_with(hold::Knows::asks);
            let began = Instant::now();
            while board.prepare(&home, &s, true) && began.elapsed() < Duration::from_millis(3) {}
        }
        // it is held: it lifts, and all of them can be moved (board.rs)
        let lifts = on.filter(|(_, held)| *held >= hold::HOLDS).map(|on| on.0).filter(|_| !let_go());
        if lifts.is_some() || std::mem::take(&mut wants_edit) {
            let now = Instant::now();
            let press_was = press.take().map(|p| {
                let was = (p.name.clone(), p.size());
                stage.keep(p.into_canvas());
                was
            });
            drop_landing(&mut landing, &mut stage);
            unblur(&mut c);
            s.pressed = None;
            home.editing = true;
            home.arrange_for(&s.apps, &s);
            meter::part("begins", || board.begins(&mut home, &s, false));
            if let (Some(i), Some(d)) = (lifts, drag.take()) {
                println!("home: {} is held", s.apps[i].name);
                let size = press_was.filter(|p| p.0 == s.apps[i].name).map_or((1.0, 0.0), |p| p.1);
                let at = d.trail.last();
                meter::part("lifts", || board.lifts(i, size, at, d.trail, &mut home, &s, now));
            }
            knows.get_or_insert_with(hold::Knows::asks);
            println!("home: edit mode began in {:.1} ms", now.elapsed().as_secs_f64() * 1000.0);
        }
        if several != home.editing {
            several = home.editing;
            beside::says(move || _ = violet::sys(if several { "multitouch 1" } else { "multitouch 0" }));
        }
        // (the foot comes up once it is known what can be done there)
        if home.editing {
            let known = knows.as_ref().map(|hears| hears.try_recv());
            if known.as_ref().is_some_and(|k| !matches!(k, Err(mpsc::TryRecvError::Empty))) {
                knows = None;
                meter::part("learns", || board.learns(known.and_then(Result::ok).unwrap_or_default(), &mut home, &s, Instant::now()));
            }
        }
        // the tiles can be moved: each of them where it is now, and the foot over them
        if home.editing && renaming.is_none() && frame_due && !board.rests(&home) {
            let (now, drawing) = (frame_now, Instant::now());
            home.motion_ms = boot_at.elapsed().as_secs_f64() * 1000.0;
            meter::part("tiles", || board.frame(&mut c, &mut home, &mut s, &fonts, now));
            grid.set(home.scroll);
            if board.over() {
                meter::part("leaves", || leaves_edit(&mut c, &mut home, &s, &fonts, &mut board));
                if !throws.keeps() {
                    board.forget();
                }
                println!("home: edit mode ended in {:.1} ms", drawing.elapsed().as_secs_f64() * 1000.0);
            }
            let all = c.bounds();
            meter::part("shown", || show(&mut c, &mut screen, all, &home, &s));
            showed_frame = true;
            if edit_meter.0 == 0 {
                edit_meter.2 = drawing;
            }
            edit_meter = (edit_meter.0 + 1, edit_meter.1 + drawing.elapsed(), edit_meter.2, Instant::now());
        }
        if !home.editing && edit_meter.0 > 0 {
            let (n, drew, first, last) = edit_meter;
            println!("home: edit mode {} frames, drawn avg {:.1} ms, a frame every {:.1} ms", n, drew.as_secs_f64() * 1000.0 / n as f64, last.duration_since(first).as_secs_f64() * 1000.0 / (n.max(2) - 1) as f64);
            edit_meter = (0, Duration::ZERO, Instant::now(), Instant::now());
        }
        if foot_moves && !showed_frame && !home.editing {
            // (nothing of Home was drawn: where the foot lay it is still in `c`. Said to be drawn anew, that was kept as Home's own, and once the foot had gone half of it stood there and went along with the tiles)
            show(&mut c, &mut screen, NOTHING, &home, &s);
            showed_frame = true;
        }
        // the Rename sheet rising or falling, with its keyboard
        if let Some(r) = renaming.as_mut().filter(|r| r.moving() && frame_due) {
            let now = frame_now;
            r.drawn = now;
            r.keyboard.advance(now);
            let all = c.bounds();
            if r.gone() {
                let r = renaming.take().unwrap();
                unblur(&mut c);
                c.copy_rows(&r.under, 0, c.h as i32);
                stage.keep_screen(r.under);
                board.again();
                if throws.keeps() && !home.editing {
                    board.foot(&mut home, &s, frame_now);
                }
                if owe_draw && !home.editing {
                    owe_draw = false;
                    draw(&mut c, &mut s, &home, &glance, &mut screen);
                } else {
                    show(&mut c, &mut screen, all, &home, &s);
                }
            } else {
                r.draw(&mut c, &home.fonts, &fonts, all);
                show(&mut c, &mut screen, all, &home, &s);
            }
            showed_frame = true;
        }
        // its keyboard's own time: delete repeats while held, the letter above the finger goes
        if let Some(r) = renaming.as_mut().filter(|r| !r.moving()) {
            if let Some(area) = if frame_due || !r.field.moving() { r.turn() } else { None } {
                r.draw(&mut c, &home.fonts, &fonts, area);
                show(&mut c, &mut screen, area, &home, &s);
                showed_frame = true;
            }
            let (keys, redraw) = r.keyboard.tick();
            if redraw || !keys.is_empty() {
                let (changed, _) = r.typed(keys);
                let area = if changed { r.keyboard_area().union(rename::Rename::field_area()) } else { r.keyboard_area() };
                r.draw(&mut c, &home.fonts, &fonts, area);
                show(&mut c, &mut screen, area, &home, &s);
            }
        }
        // a tile pressed, going down or coming back up on the press spring
        if let Some(p) = press.as_mut() {
            let moved = s.apps.iter().position(|a| a.name == p.name).and_then(|i| home.tile_rect(i)) != Some(p.rect);
            if home.editing || home.searching || pull.is_some() {
                drop_press(&mut press, &mut stage);
            } else if grid.moving() || drag_was_scroll.is_some() {
                // (it is laid down as the tiles move: `scroll_tiles`)
            } else if p.down && s.pressed.and_then(|i| s.apps.get(i)).is_none_or(|a| a.name != p.name) {
                // whatever the finger did, it has let go of this tile: no tile stays down under none
                p.release(&home, &s);
            } else if moved {
                // the tiles stand elsewhere than they did under it: it is over
                let r = all_at_rest(&mut c, &home, &s, &fonts, (&mut press, &mut None, &mut given_up, &mut stage));
                show(&mut c, &mut screen, r, &home, &s);
                showed_frame = true;
            } else if p.moving() && frame_due {
                let r = p.rect;
                p.frame(&mut c, frame_now);
                over_key(&mut c, &home, &s, r);
                show(&mut c, &mut screen, r, &home, &s);
                showed_frame = true;
                if p.over() {
                    // back at its size: the tile as Home draws it
                    drop_press(&mut press, &mut stage);
                    home.draw(&mut c, &fonts, &s, r);
                    show(&mut c, &mut screen, r, &home, &s);
                }
            } else if p.over() {
                drop_press(&mut press, &mut stage);
            }
        }
        if home.searching && pull.is_none() {
            // the keyboard's own time: delete repeats while held, the letter above the finger goes
            let (keys, redraw) = home.keyboard.tick();
            if redraw || !keys.is_empty() {
                typed(&mut home, &s, keys, &mut c, &fonts, &mut screen, None);
            }
            // what is taken of its words, and the caret
            if frame_due || !home.field.moving() {
                if let Some(part) = home.field.turn(&home.query, &home.keyboard) {
                    home.draw(&mut c, &fonts, &s, part);
                    show(&mut c, &mut screen, part, &home, &s);
                    showed_frame = true;
                }
                if home.field.took() {
                    drag = None;
                    s.pressed = None;
                }
            }
        }
        // a new tile that arrives, a frame each frame of the panel; whole at the end
        if let Some(l) = landing.as_mut() {
            if home.editing || home.searching || pull.is_some() || grid.moving() || l.over(frame_now) {
                let r = l.rect;
                println!("{}", l.report());
                drop_landing(&mut landing, &mut stage);
                home.draw(&mut c, &fonts, &s, r);
                show(&mut c, &mut screen, r, &home, &s);
                showed_frame = true;
            } else if frame_due {
                let r = l.rect;
                l.frame(&mut c, frame_now);
                over_key(&mut c, &home, &s, r);
                show(&mut c, &mut screen, r, &home, &s);
                showed_frame = true;
            }
        }
        if frame_due && had_deadline && !showed_frame {
            screen.skip_frame();
        }
        // while a finger or a throw moves the tiles, nothing else is drawn or asked for
        if drag.is_some() || on_keys || grid.moving() {
            missed.passes(&mut home, &s, boot_at);
            continue;
        }
        // (after what is looked for since Home was left: newer than that then, and not in its way)
        let flies = catch_up.flies(Instant::now());
        if !polling && !flies && !catch_up.waits() {
            let full = last_status.elapsed() >= STATUS_PERIOD;
            if full || last_agent.elapsed() >= agent_period(&s) {
                if full { last_status = Instant::now(); }
                last_agent = Instant::now();
                polling = requests.send((full, apps_epoch, s.clone())).is_ok();
            }
        }
        // search's picture, drawn ahead a strip a frame while nothing else moves, so the first
        // frame of a pull has it at hand (drawn there it held the finger 70 to 85 ms on the phone)
        if focused && !flies && pull.is_none() && landing.is_none() && !home.searching && !home.editing {
            // and once it is there, the canvases Home wants for a tile that is pressed, one a frame (stage.rs)
            // (not while the tiles coast or a finger is down: a canvas of the screen's size made
            // is a few ms on the phone, kept out of the frames of a movement; nor after memory
            // ran low, until Home is shown anew)
            let ready = pull::prepare(&mut home, &s, &fonts);
            ahead_done = if ready && ahead && press.is_none() && drag.is_none() && !grid.moving() && !home.bins.moving() {
                stage.prepare(tile_size(&home))
            } else {
                ready && !ahead
            };
            // (one can be had back: the pictures of all of them are made, one a frame)
            if throws.keeps() && !home.bins.moving() {
                ahead_done &= !board.prepare(&home, &s, false);
            }
        } else {
            ahead_done = true;
        }
        if let Some(v) = pending_whatsnew_seen {
            if !whats_new::is_trial() && whats_new::write_seen_to(std::path::Path::new(whats_new::SEEN_PATH), v) {
                pending_whatsnew_seen = None;
            }
        }
        if focused {
            if let Some(wn) = whats_new_screen.as_ref() {
                let now = Instant::now();
                if wn.finished_closing(now) {
                    let mv = wn.mark_version;
                    whats_new_screen = None;
                    if let Some(v) = mv {
                        if !whats_new::is_trial() {
                            let _ = whats_new::write_seen_to(std::path::Path::new(whats_new::SEEN_PATH), v);
                        } else {
                            pending_whatsnew_seen = Some(v);
                        }
                    }
                    owe_draw = false;
                    draw(&mut c, &mut s, &home, &glance, &mut screen);
                } else if wn.animating(now) || whats_new_boil_last.elapsed() >= Duration::from_millis(260) {
                    whats_new_boil_last = now;
                    let all = c.bounds();
                    if wn.offset_y(now) > 0.0 {
                        home.draw(&mut c, &fonts, &s, all);
                    }
                    wn.draw(&mut c, &home.fonts, now);
                    show(&mut c, &mut screen, all, &home, &s);
                }
            }
        }
        if focused && !flies && !home.searching && !home.editing && s.offer_sheet.is_none() && renaming.is_none() && whats_new_screen.is_none() && !grid.moving() && drag.is_none() && pull.is_none() && !showed_frame {
            if owe_draw || !layout_matches_canvas(&home, &s) {
                // Never stamp partial icon patches onto a surface drawn for a different layout/grid_y.
                owe_draw = false;
                home.motion_ms = boot_at.elapsed().as_secs_f64() * 1000.0;
                draw_settled(&mut c, &mut s, &home, &glance, &mut screen, &mut stage);
            } else {
            let pictures_began = Instant::now();
            let before = home.motion_ms;
            home.motion_ms = boot_at.elapsed().as_secs_f64() * 1000.0;
            let mut dirty = Rect::new(0, 0, 0, 0);
            // Sound levels are polled on the background `home-sound-poll` thread; consume the
            // latest sample here without blocking the UI thread.
            let sample = sound_latest.try_lock().ok().and_then(|mut g| g.take());
            let (sampled_at, levels) = match sample {
                Some((at, lv)) => (Some(at), lv),
                None => (None, Vec::new()),
            };
            let dt = sampled_at.map_or(0.0, |at| at.saturating_duration_since(last_sound).as_secs_f32());
            if let Some(at) = sampled_at {
                last_sound = at;
            }
            missed.begins(&home, &s);
            for i in 0..s.apps.len() {
                let name = s.apps[i].name.as_str();
                // (the tile an application is landing in is drawn by its landing; one going down
                // or up under a finger by its press)
                if landing.as_ref().is_some_and(|l| l.name == name) || press.as_ref().is_some_and(|p| p.moving() && p.name == name) {
                    continue;
                }
                let moved = if let Some((_, level)) = levels.iter().find(|(n, _)| n == name) {
                    match *level {
                        Some(level) => {
                            home.live.entry(name.to_string()).or_default().push(level, dt);
                            true
                        }
                        None => home.live.remove(name).is_some(),
                    }
                } else if tells(name) && !s.running.contains(&s.apps[i].path()) {
                    home.live.remove(name).is_some()
                } else {
                    false
                };
                let area = if moved { home.picture_rect(i, bento::picture(name)) } else { home.changed_picture(&s, i, before) };
                let area = if missed.next(name) { home.film_area(i, bento::picture(name)).or(area) } else { area };
                if let Some(r) = area {
                    unblur_if_touched(&mut c, r);
                    home.draw(&mut c, &fonts, &s, r);
                    dirty = dirty.union(r);
                }
            }
            // (9 Dec) the build on Home's picture, drawn by a pen round and round, or growing
            if let Some(r) = home.changed_update(&s, before) {
                unblur_if_touched(&mut c, r);
                home.draw(&mut c, &fonts, &s, r);
                dirty = dirty.union(r);
            }
            if let Some(r) = home.changed_build(&s, before) {
                unblur_if_touched(&mut c, r);
                home.draw(&mut c, &fonts, &s, r);
                dirty = dirty.union(r);
            }
            // (9 Dec) the agent's key: all of it when what it says changed (the agent's voice,
            // an app built a moment ago), else its ring while it moves
            let said = s.changed.take_if(|c| c.gone(Instant::now())).is_some();
            let says = home.key_stands(&s).then(|| key::doing(&s, Instant::now()));
            if says != key_said || said {
                // what it says changed: it moves there from where it stands (key.rs `Motion`)
                if let (Some(d), Some(form)) = (says.as_ref(), key::form()) {
                    home.key_motion.go(form, d, &home.fonts, violet::frame::time());
                }
                key_said = says;
                let r = key::area();
                unblur_if_touched(&mut c, r);
                home.draw(&mut c, &fonts, &s, r);
                dirty = dirty.union(r);
            } else if let Some(r) = home.key_moving(&s) {
                // while it moves (its width, its words, its pulse): every frame
                unblur_if_touched(&mut c, r);
                home.draw(&mut c, &fonts, &s, r);
                dirty = dirty.union(r);
            } else if let Some(r) = home.changed_key(&s, before) {
                unblur_if_touched(&mut c, r);
                home.draw(&mut c, &fonts, &s, r);
                dirty = dirty.union(r);
            }
            // (9 Dec) the first run's key while the phone joins a network: its ring turns
            if let Some(r) = home.changed_setup(&s, before) {
                unblur_if_touched(&mut c, r);
                home.draw(&mut c, &fonts, &s, r);
                dirty = dirty.union(r);
            }
            if !dirty.is_empty() {
                // the pictures' films go at their own pace (12 to 20 a second): not a movement for
                // the meter, whose "home: movement" lines are for the tiles under a finger
                violet::frame::paced();
                show(&mut c, &mut screen, dirty, &home, &s);
            }
            let took = pictures_began.elapsed();
            if took > Duration::from_millis(12) {
                println!("home: pictures took {} ms ({} running, area {}x{})", took.as_millis(), s.running.len(), dirty.width(), dirty.height());
            }
            }
        } else {
            missed.passes(&mut home, &s, boot_at);
        }
        if last_fetch.elapsed() > Duration::from_secs(if online { 3600 } else { 60 }) {
            last_fetch = Instant::now();
            refresh();
        }
        if let Ok((full, snap_epoch, update)) = snapshots.try_recv() {
            polling = false;
            let setup = (s.setup, s.setup_shown());
            let (wifi_name, wifi_joining) = (s.wifi_name.clone(), s.wifi_joining);
            let (apps, running, shield, wifi, battery, charging, listening, notice, can_lock) = (
                s.apps.clone(),
                s.running.clone(),
                s.shield.clone(),
                s.wifi,
                s.battery,
                s.charging,
                s.listening,
                s.notice.clone(),
                s.can_lock,
            );
            s.agent = update.agent;
            let build = s.build.clone();
            let prev_update = s.update.clone();
            let prev_mac_offer = s.mac_offer.clone();
            let next_offer = filter_dismissed_offer(update.mac_offer, &mut dismissed_offer);
            let had_sheet = s.offer_sheet.is_some();
            let mut moved = take_mac_offer(&mut home, &mut s, next_offer);
            if had_sheet && s.offer_sheet.is_none() {
                unsheeted = Some(Instant::now());
            }
            if full {
                moved |= take_update(&mut home, &mut s, update.update);
                if snap_epoch == apps_epoch {
                    has_come(&mut home, &mut s, update.build.as_ref(), &update.apps);
                }
                moved |= take_polled_build(&mut home, &mut s, update.build, (snap_epoch, apps_epoch), boot_at);
                if snap_epoch == apps_epoch {
                    installed = update.apps;
                    s.apps = shown_once(&mut home, &s, &installed, visit);
                } else {
                    last_status = Instant::now() - STATUS_PERIOD;
                }
                s.running = update.running;
                s.shield = update.shield;
                s.wifi = update.wifi;
                s.wifi_name = update.wifi_name;
                s.wifi_joining = update.wifi_joining;
                s.battery = update.battery;
                s.charging = update.charging;
                s.listening = update.listening;
                s.notice = update.notice;
                s.can_lock = update.can_lock;
                s.setup = update.setup;
                if apps != s.apps {
                    s.pressed = s.pressed.and_then(|i| still_the_tile(i, &apps, &s.apps));
                    art.prepare(&fonts, &s.apps);
                }
            }
            if apps != s.apps || moved {
                home.arrange_for(&s.apps, &s);
                slid = Some(Instant::now());
                // the tiles moved: a landing's box is not its tile's any more, and the runtime
                // and UI tree are told where they stand now (land.rs)
                drop_landing(&mut landing, &mut stage);
                land::publish(&home, &s);
            }
            if wifi != ui::WifiStatus::Connected && s.wifi == ui::WifiStatus::Connected && glance.is_none() {
                last_fetch = Instant::now();
                refresh();
            }
            let tick = glance.as_ref().and_then(|g| g.now()).map(|t| (t.day, t.hour, t.minute));
            // On the handset, Home's own status bar is a no-op (`draw_own_status` is macOS-only),
            // and shield/charging/listening/notice/can_lock are never drawn by Home. Skip full
            // redraws for invisible status fields, and dirty-rect only changed `running` lamps.
            let full_changed = apps != s.apps
                || moved
                || setup != (s.setup, s.setup_shown())
                || (s.setup_shown() && (wifi != s.wifi || wifi_name != s.wifi_name || wifi_joining != s.wifi_joining))
                || build != s.build
                || prev_update != s.update
                || prev_mac_offer != s.mac_offer
                || hand::over(Instant::now())
                || (cfg!(not(target_env = "musl")) && (tick != shown_tick || wifi != s.wifi || battery != s.battery));
            let running_changed = running != s.running;
            let _ = (&shield, charging, listening, &notice, can_lock);
            if full_changed {
                shown_tick = tick;
                if renaming.is_some() || whats_new_screen.is_some() {
                    // (under the Rename sheet or What's new screen: once they are gone)
                    owe_draw = true;
                } else if home.editing {
                    // (its frames draw the tiles; what else stands on its page may say something else now)
                    s.now = glance.as_ref().and_then(|g| g.now());
                    if apps != s.apps {
                        board.changes(&mut home, &s, Instant::now());
                    }
                    board.renew(None);
                    owe_draw = true;
                } else {
                    // (behind an application, or under one closing over it)
                    board.forget();
                    draw_settled(&mut c, &mut s, &home, &glance, &mut screen, &mut stage);
                }
                // (a tile still taking its landing is drawn at its size of the moment again)
                if let Some(l) = landing.as_mut() {
                    let r = l.rect;
                    l.frame(&mut c, violet::frame::time());
                    over_key(&mut c, &home, &s, r);
                    show(&mut c, &mut screen, r, &home, &s);
                }
            } else if running_changed {
                if renaming.is_some() || whats_new_screen.is_some() {
                    owe_draw = true;
                } else if home.editing {
                    board.renew(None);
                } else if !home.searching {
                    board.forget();
                    let screen_bounds = c.bounds();
                    let mut dirty = Rect::new(0, 0, 0, 0);
                    let mut apart = stage.screen();
                    for (i, app) in s.apps.iter().enumerate() {
                        let path = app.path();
                        if running.contains(&path) == s.running.contains(&path) {
                            continue;
                        }
                        // (one that lands, or takes its application, is drawn whole at the end of that)
                        if landing.as_ref().is_some_and(|l| l.name == app.name) || press.as_ref().is_some_and(|p| p.moving() && p.name == app.name) {
                            continue;
                        }
                        if let Some(r) = home.tile_rect(i) {
                            let r = r.intersect(screen_bounds);
                            if !r.is_empty() {
                                unblur_if_touched(&mut c, r);
                                land::draw_apart(&mut c, &mut apart, r, |cv, part| home.draw(cv, &fonts, &s, part));
                                over_key(&mut c, &home, &s, r);
                                dirty = dirty.union(r);
                            }
                        }
                    }
                    stage.keep_screen(apart);
                    if !dirty.is_empty() {
                        violet::frame::paced();
                        show(&mut c, &mut screen, dirty, &home, &s);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/live_appearance.rs"]
mod live_appearance;

#[cfg(test)]
mod preview {
    use super::ui;

    /// `SHOTS=DIR cargo test -p home pictures`: Home and what it opens, each at rest; with DARK=1 in the dark.
    #[test]
    fn pictures() {
        use std::time::{Duration, Instant};
        use violet::{faceplate::{self as fp, kit::shots}, Canvas, Fonts, H, W};
        if !shots::wanted() {
            return;
        }
        let _look = fp::look::hold_worn();
        shots::wear(if std::env::var_os("DARK").is_some() { &[("appearance", "dark"), ("ground", "950"), ("box", "850")] } else { &[] });
        let (fonts, f) = (Fonts::faceplate(), fp::Typography::load());
        let mut s = state(2);
        s.running.clear();
        let shot = |name: &str, s: &ui::State, set: &dyn Fn(&mut super::bento::Home)| {
            let mut home = super::bento::Home::new();
            home.layout = Default::default();
            home.motion_ms = 60_000.0;
            home.arrange_for(&s.apps, s);
            set(&mut home);
            let mut cv = Canvas::new(W, H);
            let all = cv.bounds();
            home.draw(&mut cv, &fonts, s, all);
            super::glaze(&mut cv, all, &home, s);
            shots::keep(&format!("home-{name}"), &cv);
            (home, cv)
        };
        let (_, page) = shot("1-rest", &s, &|_| ());
        shot("2-scrolled", &s, &|h| h.scroll = 90.0);
        shot("2b-end", &s, &|h| h.scroll = h.max_scroll_for(&s));
        for (name, query) in [("4-search", ""), ("5-found", "co"), ("5b-one", "music"), ("6-nobody", "zebra"), ("6b-timer", "timer 5 minutes"), ("6c-long", "how do I change what the key at the foot of Home says")] {
            shot(name, &s, &|h| { h.searching = true; h.query = query.into(); });
        }
        for (name, setup) in [("7-wifi", ui::Setup::Wifi), ("7b-mac", ui::Setup::Pair)] {
            let mut s = state(2);
            (s.setup, s.wifi) = (setup, if setup == ui::Setup::Wifi { ui::WifiStatus::Off } else { ui::WifiStatus::Connected });
            shot(name, &s, &|_| ());
        }

        let mut sim = crate::carrysim::Sim::new(&[], false);
        sim.frames(60, |_| {});
        shots::keep("home-3-edit", &sim.c);

        let t0 = Instant::now();
        let mut under = Canvas::new(W, H);
        under.copy_rows(&page, 0, H as i32);
        let mut name = super::rename::Rename::open("calculator", "Calculator", "Calculator", under, t0);
        (0..120).for_each(|n| { name.keyboard.advance(t0 + Duration::from_millis(16 * n)); });
        let mut cv = Canvas::new(W, H);
        std::thread::sleep(Duration::from_millis(700));
        let all = cv.bounds();
        name.draw(&mut cv, &f, &fonts, all);
        shots::keep("home-9c-rename", &cv);
    }

    #[test]
    fn live_appearance_home_grid() {
        let _look = violet::faceplate::look::hold_worn();
        let fonts = violet::Fonts::faceplate();
        let s = crate::pull::tests::state();
        let mut home = super::bento::Home::new();
        super::live_appearance::verify("home", |cv| {
            home.clear_tile_cache();
            home.arrange_for(&s.apps, &s);
            home.draw(cv, &fonts, &s, cv.bounds());
        });
    }

    /// What scrolls up on Home goes softly out of sight under the time (27 December: icons went through it there with their tops cut off). At rest nothing lies
    /// there, and in search the field does.
    #[test]
    fn home_goes_softly_out_of_sight_under_the_time_once_it_is_scrolled() {
        let mut home = super::bento::Home::new();
        assert_eq!(super::edge_scroll(&home), None);
        home.scroll = 14.0;
        assert_eq!(super::edge_scroll(&home), Some(14.0));
        home.editing = true;
        assert_eq!(super::edge_scroll(&home), Some(14.0));
        home.searching = true;
        assert_eq!(super::edge_scroll(&home), None);
    }

    #[test]
    fn what_does_not_open_says_why_in_plain_words() {
        for (answer, says) in [
            ("error /apps/compass is still being checked after the restart (40% done)", "The phone is still checking it. One moment"),
            ("error too many apps running", "Too much is open right now"),
            ("error /apps/compass not found", "Try it once more"),
        ] {
            assert_eq!(super::why(answer), says);
        }
        assert_eq!(super::called(&ui::App { name: "store".into(), title: "Store".into() }), ui::display_label(&ui::App { name: "store".into(), title: "Store".into() }));
    }

    /// How long one frame takes to draw on the processor (the software path), for the
    /// report on smoothness: `cargo test -p home --release -- --ignored --nocapture frame_time`.
    #[test]
    #[ignore]
    fn frame_time() {
        use std::time::Instant;
        use violet::{Canvas, Fonts, Rect, H, W};
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
        let fonts = Fonts::faceplate();
        let s = state(0);
        let mut home = super::bento::Home::new();
        home.arrange(&s.apps);
        let mut cv = Canvas::new(W, H);
        let whole = Rect::new(0, 0, W as i32, H as i32);
        home.draw(&mut cv, &fonts, &s, whole);
        let time = |label: &str, frames: usize, mut frame: Box<dyn FnMut(usize) + '_>| {
            let start = Instant::now();
            for i in 0..frames {
                frame(i);
            }
            println!("{label}: {:.2} ms a frame", start.elapsed().as_secs_f64() * 1000.0 / frames as f64);
        };
        time("Home, the whole screen drawn", 200, Box::new(|_| home.draw(&mut cv, &fonts, &s, whole)));
        let tile = home.tile_rect(1).unwrap();
        time("Home, one tile drawn (a press)", 2000, Box::new(|_| home.draw(&mut cv, &fonts, &s, tile)));
        let presented = Canvas::new(W, H);
        let mut pull = super::pull::Pull::begin(&mut home, &s, &fonts, &presented);
        pull.follow(30.0);
        pull.draw(&mut cv, &mut home, &s, &fonts);
        time("Home pulled, following the finger (tiles and field moved)", 300, Box::new(|i| {
            pull.follow(20.0 + (i % 60) as f32);
            pull.draw(&mut cv, &mut home, &s, &fonts);
        }));
        time("Home making room for search (tiles receding and fading, results arriving)", 300, Box::new(|i| {
            pull.at(1.0, 0.1 + 0.8 * (i % 30) as f32 / 30.0);
            pull.draw(&mut cv, &mut home, &s, &fonts);
        }));
        // a frame at each moment of the pull (diag-pull pull-5's states): made row by row with
        // rows copied and rows without ink left out, and every pixel made (as before round 4)
        for (sp, go) in [(0.2, 0.0), (0.4, 0.0), (0.5, 0.0), (0.62, 0.0), (0.7, 0.0), (0.8, 0.0), (1.0, 0.0), (1.5, 0.0), (1.0, 0.3), (1.0, 1.0)] {
            let mut each = |opt: bool| {
                pull.set_opt(opt);
                pull.at(sp, go);
                pull.draw(&mut cv, &mut home, &s, &fonts);
                let start = Instant::now();
                for _ in 0..200 {
                    pull.draw(&mut cv, &mut home, &s, &fonts);
                }
                start.elapsed().as_secs_f64() * 1000.0 / 200.0
            };
            let (quick, whole) = (each(true), each(false));
            println!("  sp {sp:.2} go {go:.1}: {quick:.3} ms a frame (every pixel made: {whole:.3} ms)");
        }
        pull.set_opt(true);
        // search's stretch (round 4): the field and what was found, the keyboard left alone
        let mut searching = Canvas::new(W, H);
        home.searching = true;
        home.draw(&mut searching, &fonts, &s, whole);
        let mut stretch = super::pull::Pull::stretch(&mut home, &s, &fonts, &searching, 400.0, 1_000_000);
        time("search stretched by a finger", 300, Box::new(|i| {
            stretch.stretch_to(400.0 + (i % 60) as f32 * 2.0 - 60.0, 1_000_000 + 8_000 * (i as u64 + 1));
            stretch.draw(&mut cv, &mut home, &s, &fonts);
        }));
        // a pull's first frame: begun on the screen as it is, search's picture drawn ahead lent
        // to it and given back at its end (round 4; it was copied, 4.6 MB, on this frame)
        drop((pull, stretch));
        home.searching = false;
        super::pull::forget();
        while !super::pull::prepare(&mut home, &s, &fonts) {}
        let mut screen = Canvas::new(W, H);
        home.draw(&mut screen, &fonts, &s, whole);
        time("a pull's first frame (begun, search's picture lent, drawn)", 100, Box::new(|_| {
            let mut p = super::pull::Pull::begin(&mut home, &s, &fonts, &screen);
            p.follow(6.0);
            p.draw(&mut cv, &mut home, &s, &fonts);
        }));
        let mut copy = Canvas::new(W, H);
        time("  (the copy of search's picture it no longer makes)", 100, Box::new(|_| copy.px.copy_from_slice(&screen.px)));
    }

    /// 18-app Studio scroll + glaze benchmark: `cargo test -p home --release -- --ignored --nocapture scroll_frame_time`.
    #[test]
    #[ignore]
    fn scroll_frame_time() {
        use std::time::Instant;
        use violet::{Canvas, Fonts, Rect, H, W};
        let _look = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::settings_from(violet::faceplate::look::PHONE_BASE));
        let fonts = Fonts::faceplate();
        let s = many();
        let mut home = super::bento::Home::new();
        home.arrange(&s.apps);
        let max = home.max_scroll();
        let whole = Rect::new(0, 0, W as i32, H as i32);
        let mut cv = Canvas::new(W, H);
        home.draw(&mut cv, &fonts, &s, whole);
        let t0 = Instant::now();
        let frames = 120usize;
        for f in 0..frames {
            let was = home.scroll;
            let next = ((f as f32 * 7.5) % max).max(0.0);
            home.scroll = super::bento::snap_within(next, max);
            super::unblur(&mut cv);
            super::move_tiles(&mut cv, &home, &s, &fonts, was, false);
            super::glaze(&mut cv, whole, &home, &s);
        }
        println!("18-app Studio scroll+glaze (cached): {:.3} ms a frame", t0.elapsed().as_secs_f64() * 1000.0 / frames as f64);
        let mut s_wifi = many();
        s_wifi.setup = super::ui::Setup::Wifi;
        home.scroll = 0.0;
        home.clear_tile_cache();
        home.draw(&mut cv, &fonts, &s_wifi, whole);
        let t_w = Instant::now();
        for f in 0..frames {
            let was = home.scroll;
            let next = ((f as f32 * 7.5) % max).max(0.0);
            home.scroll = super::bento::snap_within(next, max);
            super::unblur(&mut cv);
            super::move_tiles(&mut cv, &home, &s_wifi, &fonts, was, false);
            super::glaze(&mut cv, whole, &home, &s_wifi);
        }
        println!("18-app Studio+WifiSetup scroll+glaze (cached): {:.3} ms a frame", t_w.elapsed().as_secs_f64() * 1000.0 / frames as f64);
        let t1 = Instant::now();
        for _ in 0..frames {
            home.clear_tile_cache();
            home.draw(&mut cv, &fonts, &s, whole);
        }
        println!("18-app Studio whole redraw (cold uncached): {:.3} ms a frame", t1.elapsed().as_secs_f64() * 1000.0 / frames as f64);
        let t2 = Instant::now();
        for _ in 0..frames {
            home.draw(&mut cv, &fonts, &s, whole);
        }
        println!("18-app Studio whole redraw (warm TileCache): {:.3} ms a frame", t2.elapsed().as_secs_f64() * 1000.0 / frames as f64);
    }

    #[test]
    fn move_tiles_with_studio_setup_matches_whole_draw() {
        use violet::{Canvas, Fonts, Rect, H, W};
        let _look = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::settings_from(violet::faceplate::look::PHONE_BASE));
        let fonts = Fonts::faceplate();
        let mut s = many();
        s.setup = super::ui::Setup::Wifi;
        let mut home = super::bento::Home::new();
        home.arrange(&s.apps);
        let max = home.max_scroll_for(&s);
        let whole = Rect::new(0, 0, W as i32, H as i32);
        let mut strip_cv = Canvas::new(W, H);
        let mut whole_cv = Canvas::new(W, H);
        home.draw(&mut strip_cv, &fonts, &s, whole);
        super::glaze(&mut strip_cv, whole, &home, &s);
        for next in [6.0, 14.0, 28.0, 48.0, 96.0, 40.0, 10.0, 0.0] {
            let was = home.scroll;
            home.scroll = super::bento::snap_within(next, max);
            super::unblur(&mut strip_cv);
            assert!(super::move_tiles(&mut strip_cv, &home, &s, &fonts, was, false) || home.scroll == was);
            super::glaze(&mut strip_cv, whole, &home, &s);
            home.draw(&mut whole_cv, &fonts, &s, whole);
            super::glaze(&mut whole_cv, whole, &home, &s);
            assert!(strip_cv.px[..] == whole_cv.px[..], "pixel mismatch at scroll {}", home.scroll);
        }
    }

    /// A finger that goes up and down over Home by a pixel at a time and by many: what is behind the time and the charge is soft in every picture, once Home has left its top, never nearer to the ink there than half the way, and the edge is the one a page
    /// drawn whole has, down to its last row. (28 December: "the top edge blur and white thing at the top edge for example on the home screen is glitchy".)
    #[test]
    fn the_edge_under_the_time_is_the_same_in_every_picture_of_a_scroll() {
        use violet::{Canvas, Fonts, Rect, H, W};
        let _look = violet::faceplate::look::hold_worn();
        for dark in [false, true] {
            let mut look = violet::faceplate::look::PHONE_BASE.to_vec();
            if dark {
                look.extend([("appearance", "dark"), ("ground", "950"), ("box", "850")]);
            }
            violet::faceplate::look::wear(violet::faceplate::look::settings_from(&look));
            let (fonts, s) = (Fonts::faceplate(), many());
            let mut home = super::bento::Home::new();
            home.arrange(&s.apps);
            let (max, all) = (home.max_scroll_for(&s), Rect::new(0, 0, W as i32, H as i32));
            let (mut moved, mut whole) = (Canvas::new(W, H), Canvas::new(W, H));
            home.draw(&mut moved, &fonts, &s, all);
            super::glaze(&mut moved, all, &home, &s);
            let ground = violet::faceplate::g().chassis | 0xFF00_0000;
            let way = (0..150).map(|n| n as f32 * 0.5).chain((0..40).map(|n| 75.0 - n as f32 * 1.5)).chain([22.0, 60.0, 120.0, 31.5, 12.0, 10.0, 4.0, 0.0]);
            for (n, next) in way.enumerate() {
                let was = home.scroll;
                home.scroll = super::bento::snap_within(next, max);
                super::unblur(&mut moved);
                super::move_tiles(&mut moved, &home, &s, &fonts, was, false);
                super::glaze(&mut moved, all, &home, &s);
                if home.scroll >= 16.0 {
                    let green = |p: u32| p >> 8 & 255;
                    let rows = &moved.px[..64 * W];
                    assert!(rows.iter().all(|p| green(*p).abs_diff(green(ground)) <= 110), "dark {dark}, scrolled {}: too much of it behind the time", home.scroll);
                }
                if n % 9 == 0 || n > 180 {
                    home.draw(&mut whole, &fonts, &s, all);
                    super::glaze(&mut whole, all, &home, &s);
                    let rows = 230 * W;
                    assert!(moved.px[..rows] == whole.px[..rows], "dark {dark}, scrolled {}", home.scroll);
                    // (the second canvas has the edge on it: the first one's sharp rows are what is kept, as it was)
                    super::unblur(&mut whole);
                    super::glaze(&mut moved, super::NOTHING, &home, &s);
                    home.draw(&mut moved, &fonts, &s, all);
                    super::glaze(&mut moved, all, &home, &s);
                }
            }
        }
    }

    /// The pull to search filmed frame by frame on the Mac, as the phone would show it: slow
    /// pulls, a fast throw, a reversal, a pull let go short, repeated pulls, and the close.
    /// Every frame is compared with the one before: a flash is a frame that differs from both
    /// its neighbours much more than they differ from each other. `FILM_DIR=/abs/path cargo
    /// test -p home -- --ignored --nocapture pull_film` also writes every frame (PPM).
    #[test]
    #[ignore]
    fn pull_film() {
        use std::time::{Duration, Instant};
        use violet::{Canvas, Fonts, Rect, H, W};
        let _look = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
        let fonts = Fonts::faceplate();
        let s = state(0);
        let dir = std::env::var("FILM_DIR").ok();
        let whole = Rect::new(0, 0, W as i32, H as i32);
        // one changed fraction between two frames, over the area the pull draws
        let diff = |a: &Vec<u32>, b: &Vec<u32>| -> f32 {
            let top = super::pull::area().y0 as usize * W;
            let n = a[top..].iter().zip(&b[top..]).filter(|(x, y)| x != y).count();
            n as f32 / (a.len() - top) as f32
        };
        let save = |name: &str, i: usize, px: &Vec<u32>| {
            let Some(dir) = &dir else { return };
            let mut out = format!("P6\n{W} {H}\n255\n").into_bytes();
            for &p in px {
                out.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, p as u8]);
            }
            std::fs::write(format!("{dir}/{name}-{i:03}.ppm"), out).unwrap();
        };
        // (name, finger distances one a frame, then let go with this speed px/s)
        let fingers: Vec<(&str, Vec<f32>, f32)> = vec![
            ("slow", (0..60).map(|i| i as f32 * 1.5).collect(), 60.0),
            ("throw", (0..6).map(|i| i as f32 * 9.0).collect(), 1600.0),
            ("short", (0..14).map(|i| i as f32 * 1.5).collect(), 0.0),
            ("reversal", (0..30).map(|i| i as f32 * 3.0).chain((0..30).map(|i| 90.0 - i as f32 * 3.0)).collect(), -200.0),
            ("far", (0..50).map(|i| i as f32 * 6.0).collect(), 400.0),
        ];
        let mut report = Vec::new();
        for (name, path, speed) in fingers {
            let mut home = super::bento::Home::new();
            home.arrange(&s.apps);
            let mut cv = Canvas::new(W, H);
            home.draw(&mut cv, &fonts, &s, whole);
            // search's picture drawn ahead in strips, as Home does while idle
            super::pull::forget();
            let mut strips = 1;
            while !super::pull::prepare(&mut home, &s, &fonts) {
                strips += 1;
            }
            assert!(strips > 10, "{strips}");
            let mut frames = vec![cv.px.to_vec()];
            let mut pull = super::pull::Pull::begin(&mut home, &s, &fonts, &cv);
            for d in path {
                pull.follow(d);
                pull.draw(&mut cv, &mut home, &s, &fonts);
                frames.push(cv.px.to_vec());
            }
            let t0 = Instant::now();
            pull.release_at(speed, t0);
            let opened = pull.target == Some(1.0);
            for f in 1..200 {
                let done = pull.step_at(t0 + Duration::from_micros(16_667 * f));
                // (as Home does: the frame at rest is drawn too)
                pull.draw(&mut cv, &mut home, &s, &fonts);
                frames.push(cv.px.to_vec());
                if done {
                    break;
                }
            }
            // what Home draws once the pull is over (open: the caret comes over the last frame)
            home.searching = opened;
            if opened {
                home.draw_caret(&mut cv);
                let last = frames.len() - 1;
                frames[last] = cv.px.to_vec();
            }
            home.draw(&mut cv, &fonts, &s, whole);
            frames.push(cv.px.to_vec());
            let d: Vec<f32> = frames.windows(2).map(|w| diff(&w[0], &w[1])).collect();
            let mut worst = (0.0f32, 0usize);
            for i in 1..d.len().saturating_sub(1) {
                // a frame unlike both neighbours: back-and-forth
                let flash = (d[i] - d[i - 1].max(d[i + 1])).max(0.0);
                if flash > worst.0 {
                    worst = (flash, i);
                }
            }
            let last = *d.last().unwrap();
            println!("{name}: {} frames, opened {opened}, largest single change {:.3} at {:?}, worst flash {:.3} at frame {}, last pull frame against Home {:.4}",
                frames.len(), d.iter().cloned().fold(0.0, f32::max), d.iter().position(|&x| x == d.iter().cloned().fold(0.0, f32::max)), worst.0, worst.1, last);
            for (i, f) in frames.iter().enumerate() {
                save(name, i, f);
            }
            report.push((name, last));
        }
        // search's own stretch (round 4): pulled down, let go thrown, pulled up, let go still;
        // its last frame is search at rest with its caret
        for (name, path, up_after) in [("stretch-down", (1..=30).map(|k| k as f32 * 4.0).collect::<Vec<f32>>(), 8u64), ("stretch-up", (1..=20).map(|k| -(k as f32) * 4.0).collect(), 80)] {
            let mut home = super::bento::Home::new();
            home.arrange(&s.apps);
            home.searching = true;
            let mut cv = Canvas::new(W, H);
            home.draw(&mut cv, &fonts, &s, whole);
            let mut frames = vec![cv.px.to_vec()];
            let t = 1_000_000u64;
            let mut p = super::pull::Pull::stretch(&mut home, &s, &fonts, &cv, 400.0, t);
            let mut at = t;
            for d in &path {
                at += 8_000;
                p.stretch_to(400.0 + d, at);
                p.draw(&mut cv, &mut home, &s, &fonts);
                frames.push(cv.px.to_vec());
            }
            let t0 = Instant::now();
            p.stretch_up(at + up_after * 1000, t0);
            for f in 1..200 {
                let done = p.step_at(t0 + Duration::from_micros(16_667 * f));
                p.draw(&mut cv, &mut home, &s, &fonts);
                frames.push(cv.px.to_vec());
                if done {
                    break;
                }
            }
            home.draw_caret(&mut cv);
            let k = frames.len() - 1;
            frames[k] = cv.px.to_vec();
            home.draw(&mut cv, &fonts, &s, whole);
            frames.push(cv.px.to_vec());
            let d: Vec<f32> = frames.windows(2).map(|w| diff(&w[0], &w[1])).collect();
            let worst = (1..d.len().saturating_sub(1)).map(|i| (d[i] - d[i - 1].max(d[i + 1])).max(0.0)).fold(0.0f32, f32::max);
            let last = *d.last().unwrap();
            println!("{name}: {} frames, worst flash {worst:.3}, last frame against search drawn whole {last:.4}", frames.len());
            for (i, f) in frames.iter().enumerate() {
                save(name, i, f);
            }
            report.push((name, last));
        }
        for (name, last) in report {
            assert!(last < 0.002, "{name}: the frame after the pull differs from its last frame by {last}");
        }
    }

    pub(crate) fn state(extra: usize) -> ui::State {
        let t = super::clock::parse_http_date("Thu, 26 Nov 2026 02:47:33 GMT");
        let g = super::Glance { utc: t, offset: -8 * 3600, at: std::time::Instant::now(), city: "Oakland".into() };
        let mut listing: String = ui::BUILT_IN.iter().map(|(n, t)| format!("{n}\t{t}\n")).collect();
        for (n, t) in [("scorekeeper", "Scorekeeper"), ("tips", "Tip Calculator"), ("dice", "Dice")].iter().take(extra) {
            listing += &format!("{n}\t{t}\n");
        }
        ui::State {
            now: g.now(),
            apps: ui::apps(&listing),
            running: ["/apps/music".to_string()].into_iter().collect(),
            pressed: None,
            notice: None,
            can_lock: true,
            shield: ui::Shield { known: true, on: true, linked: true, warnings: 0 },
            wifi: ui::WifiStatus::Connected,
            wifi_name: String::new(),
            wifi_joining: false,
            battery: 84,
            charging: true,
            listening: true,
            agent: Default::default(),
            setup: ui::Setup::Ready,
            anim_tick: 0,
            row_scroll: [0; ui::CATEGORY_COUNT],
            build: None,
            built: None,
            update: None,
            mac_offer: None,
            offer_sheet: None,
            changed: None,
        }
    }

    /// (9 Dec) The build on Home (owner-building-ring.json): the black tile 12, 48, 336 × 84 first
    /// on Home, the tiles from 136 under it; it scrolls with them, a touch on it is the build's,
    /// and when it goes the tiles stand where they did.
    #[test]
    fn the_build_on_home_stands_first_and_the_tiles_under_it() {
        use violet::faceplate::{self as fp, building::{Build, Stage}};
        use violet::{Canvas, Fonts, Rect, H, W};
        let _look = violet::faceplate::look::hold_worn();
        let mut s = state(0);
        let mut home = super::bento::Home::new();
        let _ = super::build::show(None);
        home.arrange(&s.apps);
        let first = home.tile_rect(0).unwrap();
        assert_eq!(first.y0, fp::px(48.0));
        assert_eq!(home.build_rect(), None);
        assert_eq!(home.tile_rect(ui::BUILD), None);
        let at = std::time::Instant::now();
        assert!(super::take_build(&mut home, &mut s, Some(Build { title: "Rounds".into(), stage: Stage::Queued, share: None }), at));
        let tile = fp::bounds(12.0, 48.0, 336.0, 84.0);
        assert_eq!(home.build_rect(), Some(tile));
        assert_eq!(home.tile_rect(ui::BUILD), Some(tile));
        assert_eq!(home.tile_rect(0).unwrap(), first.offset(0, fp::px(88.0)));
        let mid = |r: Rect| ((r.x0 + r.x1) / 2, (r.y0 + r.y1) / 2);
        let (x, y) = mid(tile);
        assert_eq!(home.hit_with(&s, x, y), Some(ui::BUILD));
        let (x0, y0) = mid(home.tile_rect(0).unwrap());
        assert_eq!(home.hit_with(&s, x0, y0), Some(0));
        // the stage moves on: nothing moves
        assert!(!super::take_build(&mut home, &mut s, Some(Build { title: "Rounds".into(), stage: Stage::Installing, share: None }), at));
        // drawn: black, its words white, its line at its foot a sixth white at the first stage
        let fonts = Fonts::faceplate();
        let mut cv = Canvas::new(W, H);
        let whole = Rect::new(0, 0, W as i32, H as i32);
        s.build = Some(Build { title: "Rounds".into(), stage: Stage::Queued, share: None });
        home.draw(&mut cv, &fonts, &s, whole);
        assert_eq!(cv.get(fp::px(300.0), fp::px(58.0)) & 0xFFFFFF, 0x000000);
        assert_eq!(cv.get(fp::px(48.0), fp::px(118.0)) & 0xFFFFFF, 0xFFFFFF, "the line filled");
        assert_eq!(cv.get(fp::px(300.0), fp::px(118.0)) & 0xFFFFFF, 0x303030, "the line still to come");
        // pressed, it is the pressed black
        s.pressed = Some(ui::BUILD);
        home.draw(&mut cv, &fonts, &s, tile);
        assert_eq!(cv.get(fp::px(300.0), fp::px(58.0)) & 0xFFFFFF, 0x232323);
        s.pressed = None;
        // its Mac away: no line
        s.build = Some(Build { title: "Rounds".into(), stage: Stage::Waiting, share: None });
        home.draw(&mut cv, &fonts, &s, tile);
        assert_eq!(cv.get(fp::px(48.0), fp::px(118.0)) & 0xFFFFFF, 0x000000);
        // it scrolls with the tiles
        home.scroll = 20.0;
        assert_eq!(home.build_rect(), Some(tile.offset(0, -fp::px(20.0))));
        home.scroll = 0.0;
        // in edit mode only the tiles are touched
        home.editing = true;
        assert_ne!(home.hit_with(&s, x, y), Some(ui::BUILD));
        home.editing = false;
        // installed: the tile goes and the tiles stand where they did
        let done = Build { title: "Rounds".into(), stage: Stage::Installed, share: None };
        assert!(super::take_build(&mut home, &mut s, Some(done.clone()), at));
        assert_eq!(home.build_rect(), None);
        assert_eq!(s.built.as_ref().map(|(title, _)| title.as_str()), Some("Rounds"));
        // the agent still says so at the next look: it is not announced again
        s.built = None;
        assert!(!super::take_build(&mut home, &mut s, Some(done), at));
        assert!(s.built.is_none());
        // a poll from before the install comes in after it: it brings nothing back
        let late = || Some(Build { title: "Rounds".into(), stage: Stage::Installing, share: None });
        assert!(!super::take_polled_build(&mut home, &mut s, late(), (4, 5), at));
        assert_eq!(home.build_rect(), None);
        assert!(super::take_polled_build(&mut home, &mut s, late(), (5, 5), at));
        assert!(super::take_polled_build(&mut home, &mut s, None, (5, 5), at));
        // failed or stopped, the tile goes and nothing is announced
        assert!(super::take_build(&mut home, &mut s, Some(Build { title: "Rounds".into(), stage: Stage::Building, share: None }), at));
        assert!(super::take_build(&mut home, &mut s, None, at));
        assert!(s.built.is_none());
        assert_eq!(home.tile_rect(0).unwrap(), first);
    }

    #[test]
    fn setup_asks_for_wifi_then_pairing_and_hits_card() {
        use ui::Setup;
        let off = violet::wifi::State { link: "down".into(), ..Default::default() };
        let joining = violet::wifi::State { link: "connecting".into(), busy: Some("joining".into()), ..Default::default() };
        let up = violet::wifi::State { link: "up".into(), connected: 3, rssi: Some(-55), ..Default::default() };
        let hosting = violet::wifi::State { link: "down".into(), hosting: true, ..Default::default() };
        let no_radio = violet::wifi::State::default();
        let unavailable = violet::wifi::State { link: "unavailable".into(), ..Default::default() };

        assert_eq!(Setup::needed(&off, Some(false)), Setup::Wifi);
        assert_eq!(Setup::needed(&off, Some(true)), Setup::Wifi);
        assert_eq!(Setup::needed(&joining, None), Setup::Wifi);
        assert_eq!(Setup::needed(&up, Some(false)), Setup::Pair);
        assert_eq!(Setup::needed(&up, Some(true)), Setup::Ready);
        assert_eq!(Setup::needed(&up, None), Setup::Ready);
        assert_eq!(Setup::needed(&no_radio, Some(true)), Setup::Ready);
        assert_eq!(Setup::needed(&unavailable, Some(false)), Setup::Pair);
        assert_eq!(Setup::needed(&hosting, Some(true)), Setup::Ready);

        // QEMU/emulator mode suppresses physical-handset Wi-Fi and pairing onboarding cards
        // while leaving real handset onboarding (`emulator == false`) intact.
        assert_eq!(Setup::needed_for(&off, Some(false), true), Setup::Ready);
        assert_eq!(Setup::needed_for(&joining, None, true), Setup::Ready);
        assert_eq!(Setup::needed_for(&up, Some(false), true), Setup::Ready);
        assert_eq!(Setup::needed_for(&off, Some(false), false), Setup::Wifi);
        assert_eq!(Setup::needed_for(&up, Some(false), false), Setup::Pair);

        let _look = violet::faceplate::look::hold_worn();
        let mut s = state(0);
        let mut home = super::bento::Home::new();
        home.arrange(&s.apps);
        let card = super::bento::Home::setup_card_rect();
        let btn = super::bento::Home::setup_button_rect();
        assert!(btn.width() >= 600 && btn.height() >= 90);
        assert!(card.contains(btn.x0, btn.y0) && card.contains(btn.x1 - 1, btn.y1 - 1));
        assert_ne!(home.hit_with(&s, (btn.x0 + btn.x1) / 2, (btn.y0 + btn.y1) / 2), Some(ui::SETUP));

        for setup in [Setup::Wifi, Setup::Pair] {
            s.setup = setup;
            assert_eq!(home.hit_with(&s, (btn.x0 + btn.x1) / 2, (btn.y0 + btn.y1) / 2), Some(ui::SETUP));
            assert_eq!(home.tile_rect(ui::SETUP), Some(card));
        }
        // Hidden while an agent voice turn is active
        s.setup = Setup::Wifi;
        s.agent.phase = ui::AgentPhase::Listening;
        assert!(!s.setup_shown());
        assert_ne!(home.hit_with(&s, (btn.x0 + btn.x1) / 2, (btn.y0 + btn.y1) / 2), Some(ui::SETUP));
    }

    #[test]
    fn five_categories_and_horizontal_row_scroll() {
        let _look = violet::faceplate::look::hold_worn();
        let listing = concat!(
            "locomo\tLocomo\n",
            "afterglow\tAfterglow\n",
            "kino\tKino\n",
            "podcasts\tPodcasts\n",
            "books\tBooks\n",
            "hypernova\tHypernova\n",
            "moonlander\tMoon Lander\n",
            "orbit\tOrbit\n",
            "stack\tStack\n",
            "meld\tMeld\n",
            "bastion\tBastion\n",
            "agent\tAgent\n",
            "violet-repos\tApp Store\n",
            "obskura\tCamera\n",
            "settings\tSettings\n",
            "buzz\tChat\n",
        );
        let mut s = state(0);
        s.apps = ui::apps(listing);

        let secs = ui::layout(&s.apps, &s.row_scroll);
        let labels: Vec<&str> = secs.iter().map(|sec| sec.label).collect();
        assert_eq!(labels, ["LISTEN, WATCH & LEARN", "PLAY", "WORK", "PERSONAL", "PEOPLE"]);

        // 5 media apps & 6 games scroll horizontally; 2-item and 1-item rows stay unscrollable.
        assert!(secs[0].max_scroll > 0, "LISTEN, WATCH & LEARN should scroll horizontally");
        assert!(secs[1].max_scroll > 0, "PLAY should scroll horizontally");
        assert_eq!(secs[2].max_scroll, 0);
        assert_eq!(secs[3].max_scroll, 0);
        assert_eq!(secs[4].max_scroll, 0);

        // All 5 category bands stay strictly above the dedicated Agent status strip above the mic.
        let status = ui::transcript_rect();
        assert!(secs[4].band.y1 <= status.y0 + 24, "PEOPLE row must clear Agent status card");
        assert!(status.y1 < ui::mic_rect().y0, "Agent status card must sit above the mic dial");

        // Scrolling PLAY horizontally shifts only PLAY tiles and updates hit-testing cleanly.
        let play_idx = ui::Category::Play.index();
        let bastion_i = s.apps.iter().position(|a| a.name == "bastion").unwrap();
        let before = ui::tile_rect_scrolled(bastion_i, &s.apps, &s.row_scroll);
        assert!(before.x0 >= violet::W as i32, "6th game starts off-screen right");
        s.row_scroll[play_idx] = secs[1].max_scroll;
        let after = ui::tile_rect_scrolled(bastion_i, &s.apps, &s.row_scroll);
        assert!(after.x1 <= violet::W as i32, "6th game scrolls cleanly on-screen");
        assert_eq!(ui::hit(&s, (after.x0 + after.x1) / 2, (after.y0 + after.y1) / 2), Some(bastion_i));
        // Row 0 (LISTEN, WATCH & LEARN) did not move when PLAY scrolled.
        assert_eq!(s.row_scroll[ui::Category::ListenWatchLearn.index()], 0);
    }

    #[test]
    fn notices() {
        let _look = violet::faceplate::look::hold_worn();
        assert_eq!(super::latest_notice("DICE\trolled 6\nCHAT\tnew message\n").as_deref(), Some("CHAT · new message"));
        assert_eq!(super::latest_notice("error not allowed"), None);
        assert_eq!(super::latest_notice(""), None);
    }

    #[test]
    fn lock_button() {
        let _look = violet::faceplate::look::hold_worn();
        let mut s = state(3);
        let r = ui::lock_rect();
        let (x, y) = ((r.x0 + r.x1) / 2, (r.y0 + r.y1) / 2);
        assert_eq!(ui::hit(&s, x, y), Some(ui::LOCK));
        assert!(r.y0 >= ui::pill_rect().y1, "below the pill");
        for i in 0..s.apps.len() {
            assert!(ui::tile_rect(i, &s.apps).y0 >= r.y1, "above tile {i}");
        }
        s.can_lock = false;
        assert_eq!(ui::hit(&s, x, y), None, "no passcode: no Lock");
    }

    /// A Home of 28 tiles, as the owner's (it scrolls far).
    fn many() -> ui::State {
        let mut s = state(0);
        let names = "music recorder calculator compass notes maps arcade chess meld health pixels store settings community ladybird camera weather messages calendar scorekeeper dice tips x1 x2 x3 x4 x5 x6";
        s.apps = names.split(' ').map(|n| ui::App { name: n.into(), title: n.into() }).collect();
        s.running = ["/apps/music".to_string(), "/apps/notes".to_string()].into_iter().collect();
        // (no status of Home's own, which the Mac alone prints in Home's rows: the band prints
        // it on the phone, and moved with the rows it would be a Mac's ghost)
        s.now = None;
        s.wifi = ui::WifiStatus::Off;
        s.battery = -1;
        s
    }

    /// (27 December, in the emulator) What lies over the foot of Home at rest comes and goes, and leaves nothing of itself in Home's own picture: half of the trash had stayed there, and went along with the tiles.
    #[test]
    fn what_lay_over_the_foot_leaves_nothing_behind() {
        use violet::{Canvas, H, W};
        let _look = violet::faceplate::look::hold_worn();
        let (mut home, s, fonts) = crate::carrysim::home(&[]);
        let mut c = Canvas::new(W, H);
        let whole = c.bounds();
        home.draw(&mut c, &fonts, &s, whole);
        let clean = c.px.to_vec();
        let differ = |c: &Canvas| c.px.iter().zip(&clean).filter(|(a, b)| a != b).count();
        let picture = std::time::Duration::from_micros(16_667);
        let mut now = std::time::Instant::now();
        home.bins.has = true;
        super::board::Board::default().foot(&mut home, &s, now);
        // (as the loop does it: nothing of Home was drawn; and while it stands there once a tile under it was)
        for up in [true, false] {
            let mut n = 0;
            while home.bins.moving() {
                (n, now) = (n + 1, now + picture);
                assert!(n < 200, "it comes to rest");
                home.bins.step(now);
                super::glaze_foot(&mut c, super::NOTHING, &home);
            }
            if up {
                assert!(differ(&c) > 20_000, "it stands there");
                let tile = violet::Rect::new(20, 1500, 340, 1600);
                home.draw(&mut c, &fonts, &s, tile);
                super::glaze_foot(&mut c, tile, &home);
                home.bins.falls(now);
            }
        }
        assert_eq!(differ(&c), 0, "and is gone, to the pixel");
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
    }

    /// Home moved by its strips as it coasts (`move_tiles`) is Home drawn whole where it has
    /// come to (diag-perf perf-3: 733 to 4473 pixels differed, names torn at the strip's edge,
    /// and they jumped a pixel when Home was next drawn whole). Rows under the band are left
    /// out: on the Mac Home prints its own status there, which the band prints on the phone.
    #[test]
    fn a_coast_drawn_strip_by_strip_is_home_drawn_whole() {
        use violet::{Canvas, Fonts, Rect, H, W};
        let _look = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
        let fonts = Fonts::faceplate();
        let s = many();
        let mut home = super::bento::Home::new();
        home.arrange(&s.apps);
        let max = home.max_scroll();
        assert!(max > 300.0, "{max}");
        let whole = Rect::new(0, 0, W as i32, H as i32);
        let band = violet::faceplate::px(violet::faceplate::tokens::device::HANDSET.safe_top) as usize;
        for step in [4.0f32, 3.5, 3.75, 2.6, 7.3, 1.25, -2.6, -3.75] {
            let mut exact = if step > 0.0 { 0.0 } else { max };
            home.scroll = super::bento::snap_within(exact, max);
            let mut c = Canvas::new(W, H);
            home.draw(&mut c, &fonts, &s, whole);
            for _ in 0..40 {
                let was = home.scroll;
                exact = (exact + step).clamp(0.0, max);
                home.scroll = super::bento::snap_within(exact, max);
                super::move_tiles(&mut c, &home, &s, &fonts, was, false);
            }
            let mut fresh = Canvas::new(W, H);
            home.draw(&mut fresh, &fonts, &s, whole);
            // (a level or two of a round dot's edge, set at another sub-pixel place in floats, is
            // not a seam: more than two levels in any channel is)
            let off = |a: u32, b: u32| [0, 8, 16].iter().any(|&k| (((a >> k) & 0xff) as i32 - ((b >> k) & 0xff) as i32).abs() > 2);
            let differ = c.px[band * W..].iter().zip(&fresh.px[band * W..]).filter(|(a, b)| off(**a, **b)).count();
            let exact = c.px[band * W..].iter().zip(&fresh.px[band * W..]).filter(|(a, b)| a != b).count();
            println!("coast at {step} pt a frame: {exact} pixels differ, {differ} by more than two levels");
            assert!(differ <= 8 && exact <= 64, "{step} pt a frame: {exact} pixels differ, {differ} by more than two levels");
        }
    }

    /// (9 Dec, on the phone: white bands through the tiles and the first-run card copied up the
    /// screen as Home scrolled) the same coast in the phone's own look, Studio, with and without
    /// the card at the foot: strip by strip it is Home drawn whole.
    #[test]
    fn a_coast_in_studio_on_the_phone_is_home_drawn_whole() {
        use violet::{Canvas, Fonts, Rect, H, W};
        let _look = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::settings_from(violet::faceplate::look::PHONE_BASE));
        let fonts = Fonts::faceplate();
        for setup in [ui::Setup::Ready, ui::Setup::Wifi] {
            let mut s = many();
            s.setup = setup;
            let mut home = super::bento::Home::new();
            home.arrange(&s.apps);
            let max = home.max_scroll();
            let whole = Rect::new(0, 0, W as i32, H as i32);
            let band = violet::faceplate::px(violet::faceplate::tokens::device::HANDSET.safe_top) as usize;
            for step in [4.0f32, 7.3, 12.5, -3.75, -9.0] {
                let mut exact = if step > 0.0 { 0.0 } else { max };
                home.scroll = super::bento::snap_within(exact, max);
                let mut c = Canvas::new(W, H);
                home.draw(&mut c, &fonts, &s, whole);
                for _ in 0..40 {
                    let was = home.scroll;
                    exact = (exact + step).clamp(0.0, max);
                    home.scroll = super::bento::snap_within(exact, max);
                    super::move_tiles(&mut c, &home, &s, &fonts, was, false);
                }
                let mut fresh = Canvas::new(W, H);
                home.draw(&mut fresh, &fonts, &s, whole);
                let off = |a: u32, b: u32| [0, 8, 16].iter().any(|&k| (((a >> k) & 0xff) as i32 - ((b >> k) & 0xff) as i32).abs() > 2);
                let rows: Vec<usize> = (band..H).filter(|&y| (0..W).any(|x| off(c.px[y * W + x], fresh.px[y * W + x]))).collect();
                println!("studio coast, {setup:?}, {step} pt a frame: {} rows differ {:?} .. {:?}; card {:?}", rows.len(), rows.first(), rows.last(), super::bento::Home::setup_card_rect());
                assert!(rows.len() <= 2, "{setup:?} {step} pt a frame: {} rows differ, first {:?}", rows.len(), &rows[..rows.len().min(12)]);
            }
        }
    }

    /// Round 29: Community is installed, not the system's own: after the Store and Settings
    /// (os/shell.js's CORE leaves it out; the reference's home-dark: Store, Settings, then
    /// Community).
    #[test]
    fn community_comes_after_the_store_and_settings() {
        let _look = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
        let apps = ui::apps("community\tCommunity\nsettings\tSettings\nstore\tStore\nmusic\tMusic\nladybird\tBrowser\n");
        let names: Vec<&str> = apps.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["music", "store", "settings", "community", "ladybird"]);
    }

    /// Home's search field is in the tiles' own tone (the owner, 3 December), light and dark,
    /// not the field tone the applications keep.
    #[test]
    fn the_search_field_is_in_the_tiles_tone() {
        use violet::{Canvas, Fonts, W};
        let _look = violet::faceplate::look::hold_worn();
        for settings in [violet::faceplate::look::settings_from(&[]), violet::faceplate::look::settings_from(&[("appearance", "dark")])] {
            violet::faceplate::look::wear(settings);
            let fonts = Fonts::faceplate();
            let s = state(0);
            let mut home = super::bento::Home::new();
            home.arrange(&s.apps);
            home.searching = true;
            let mut c = Canvas::new(W, violet::H);
            let all = c.bounds();
            home.draw(&mut c, &fonts, &s, all);
            let field = super::bento::field();
            // inside the field's plate, clear of its words, and inside the first found tile
            let at = |x: i32, y: i32| c.px[y as usize * W + x as usize];
            let in_field = at(field.x1 - 40, field.y0 + 6);
            let tile_y = field.y1 + violet::faceplate::px(4.0) + 6;
            let in_tile = at(field.x0 + 6, tile_y + 4);
            assert_eq!(in_field, violet::faceplate::look().boxes.key);
            assert_eq!(in_field, in_tile);
        }
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
    }

    #[test]
    fn grid_order() {
        let _look = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
        let apps = ui::apps("scorekeeper\tScorekeeper\nsettings\tSettings\nhome\tHome\nmusic\tMusic\nladybird\tLadybird\n");
        let names: Vec<&str> = apps.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["music", "settings", "ladybird", "scorekeeper"]);
        assert_eq!(apps[1].title, "Settings");
    }

    #[test]
    fn studio_starter_layout_matches_owner_spec() {
        let _look = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::settings_from(&[("form", "studio")]));
        let apps = ui::apps("settings\tSettings\narcade\tArcade\nstore\tStore\nmissions\tMissions\n");
        let names: Vec<&str> = apps.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["missions", "store", "arcade", "settings"]);
        assert_eq!(ui::display_label(&apps[1]), "App Store", "(24 Dec, the owner: beside the OS Store)");
        let cells = super::bento::rows::pack(&apps, &std::collections::HashMap::new(), false, None);
        assert_eq!(cells[0], super::bento::Cell { column: 0, row: 0, width: 2, height: 2 });
        assert_eq!(cells[1], super::bento::Cell { column: 2, row: 0, width: 2, height: 2 });
        assert_eq!(cells[2], super::bento::Cell { column: 0, row: 2, width: 2, height: 2 });
        assert_eq!(cells[3], super::bento::Cell { column: 2, row: 2, width: 2, height: 2 });
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
    }

    /// Its tiles can be moved, and then not any more: Home stands there as it does at rest, to the pixel, with all that stands over its foot; and it was not drawn whole for that.
    #[test]
    fn home_is_at_rest_again_once_its_tiles_are_not_moved_any_more() {
        use std::time::{Duration, Instant};
        use violet::{Canvas, Fonts, H, W};
        let _look = violet::faceplate::look::hold_worn();
        let mut home = super::bento::Home::new();
        let mut s = many();
        for (key, setup, scroll) in [("bar", ui::Setup::Ready, 0.0), ("off", ui::Setup::Ready, 90.0), ("off", ui::Setup::Wifi, 0.0)] {
            violet::faceplate::look::wear(violet::faceplate::look::settings_from(&[("form", "studio"), ("theme", "studio"), ("agentKey", key)]));
            let fonts = Fonts::faceplate();
            s.setup = setup;
            home = super::bento::Home::new();
            home.layout = Default::default();
            home.layout.new_apps.insert(s.apps[1].name.clone());
            home.scroll = scroll;
            home.arrange_for(&s.apps, &s);
            let (mut c, mut rest) = (Canvas::new(W, H), Canvas::new(W, H));
            let all = c.bounds();
            home.draw(&mut rest, &fonts, &s, all);
            let (mut board, t0) = (super::board::Board::default(), Instant::now());
            home.editing = true;
            board.begins(&mut home, &s, false);
            board.learns(super::carrysim::knows(), &mut home, &s, t0);
            let r = home.tile_rect(2).unwrap();
            for kind in [violet::device::TOUCH_DOWN, violet::device::TOUCH_UP] {
                assert_eq!(board.touch(kind, (r.x0 + 60, r.y0 + 170), 1_000, &mut home, &mut s, t0), None, "it is about this one");
            }
            let at = |f: u32| t0 + Duration::from_micros(u64::from(f) * 16_667);
            (0..60).for_each(|f| board.frame(&mut c, &mut home, &mut s, &fonts, at(f)));
            assert!(c.px[..] != rest.px[..], "the foot is there");
            assert!(board.rests(&home), "and nothing moves");
            board.end(&mut home, &s, at(60));
            let mut f = 60;
            while !board.over() {
                board.frame(&mut c, &mut home, &mut s, &fonts, at(f));
                f += 1;
                assert!(f < 180, "it ends");
            }
            super::leaves_edit(&mut c, &mut home, &s, &fonts, &mut board);
            let wrong: Vec<(usize, usize)> = (0..W * H).filter(|&i| c.px[i] != rest.px[i]).map(|i| (i % W, i / W)).collect();
            assert_eq!((wrong.len(), home.scroll), (0, scroll), "{key} {setup:?}: {:?}", wrong.iter().step_by(17).collect::<Vec<_>>());
        }
        violet::faceplate::look::wear(violet::faceplate::look::settings_from(&[("form", "studio"), ("theme", "studio"), ("agentKey", "bar")]));
        home.layout = Default::default();
        home.arrange_for(&s.apps, &s);

        // `arrange_for` keeps scroll inside `setup_clearance()` rather than truncating to `max_scroll()`,
        // and `max_scroll_for` does not double-count `key::room()` when setup is visible.
        s.setup = ui::Setup::Wifi;
        assert!(home.max_scroll_for(&s) < home.max_scroll(), "setup replaces agentKey (104 < 124) without double-counting");
        violet::faceplate::look::wear(violet::faceplate::look::settings_from(&[
            ("form", "studio"),
            ("theme", "studio"),
            ("agentKey", "off"),
        ]));
        home.arrange_for(&s.apps, &s);
        let max_with_setup = home.max_scroll_for(&s);
        assert!(max_with_setup > home.max_scroll());
        home.scroll = max_with_setup;
        home.arrange_for(&s.apps, &s);
        assert_eq!(home.scroll, max_with_setup);
    }

    #[test]
    fn frame_zero_pixels_are_identical_when_nonvisual_status_fields_are_deferred() {
        use violet::{Canvas, Fonts, W, H};
        let _look = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::settings_from(&[("form", "studio")]));
        let fonts = Fonts::faceplate();
        let full = state(0);
        let mut deferred = full.clone();
        deferred.notice = Some("deferred notice".into());
        deferred.can_lock = true;
        deferred.charging = true;
        deferred.shield = ui::Shield { known: true, on: true, linked: true, warnings: 3 };
        let mut full_with_diffs = full.clone();
        full_with_diffs.notice = None;
        full_with_diffs.can_lock = false;
        full_with_diffs.charging = false;
        full_with_diffs.shield = ui::Shield::default();

        let mut home = super::bento::Home::new();
        home.arrange(&deferred.apps);
        let all = violet::Rect::new(0, 0, W as i32, H as i32);

        let mut c1 = Canvas::new(W, H);
        home.draw(&mut c1, &fonts, &full_with_diffs, all);
        let mut c2 = Canvas::new(W, H);
        home.draw(&mut c2, &fonts, &deferred, all);
        assert!(c1.px[..] == c2.px[..], "deferring non-visual status fields must produce identical frame-0 pixels");
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
    }

    /// The phone has no network: what asks for one stands at Home's foot, but not while Violet listens. As it comes and goes Home as it was
    /// drawn is not Home any more.
    #[test]
    fn what_asks_for_a_network_is_a_part_of_home_as_it_was_drawn() {
        let _look = violet::faceplate::look::hold_worn();
        let mut s = state(0);
        let mut home = super::bento::Home::new();
        home.arrange(&s.apps);
        let mut changes = |s: &ui::State| {
            let changed = !super::layout_matches_canvas(&home, s);
            super::mark_layout_drawn(&home, s);
            changed
        };
        changes(&s);
        assert!(!changes(&s));
        s.setup = ui::Setup::Wifi;
        assert!(changes(&s) && !changes(&s), "it comes");
        s.agent.phase = ui::AgentPhase::Listening;
        assert!(changes(&s) && !changes(&s), "she listens: it goes");
        s.wifi_joining = true;
        assert!(!changes(&s), "what it would say is not seen");
        s.agent = Default::default();
        assert!(changes(&s) && !changes(&s), "and comes again");
        s.setup = ui::Setup::Ready;
        assert!(changes(&s) && !changes(&s));
    }

    #[test]
    fn mac_offer_room_change_invalidates_drawn_layout_signature() {
        let _look = violet::faceplate::look::hold_worn();
        let _ = super::mac_offer::show(None);
        let _ = super::update_card::show(None);
        let _ = super::build::show(None);
        let mut s = state(0);
        let mut home = super::bento::Home::new();
        home.arrange(&s.apps);
        super::mark_layout_drawn(&home, &s);
        assert!(super::layout_matches_canvas(&home, &s));

        // Showing a mac_offer shifts grid_y even though home.cells is unchanged.
        let cells_before = home.cells.clone();
        let ready = super::mac_offer::Offer::parse_setting("app|ready|0|Pomodoro").unwrap();
        assert!(super::take_mac_offer(&mut home, &mut s, Some(ready)));
        assert_eq!(home.cells, cells_before, "grid cell coords stay identical while pixel grid_y shifts");
        assert!(!super::layout_matches_canvas(&home, &s), "drawn layout must be stale after mac_offer appears");
        assert!(!super::layout_matches_except_scroll(&home, &s));

        super::mark_layout_drawn(&home, &s);
        assert!(super::layout_matches_canvas(&home, &s));

        // Transitioning Ready (76 pt) -> Installing (86 pt) shifts grid_y by 10 pt.
        let installing = super::mac_offer::Offer::parse_setting("app|installing|20|Pomodoro").unwrap();
        assert!(super::take_mac_offer(&mut home, &mut s, Some(installing)));
        assert!(!super::layout_matches_canvas(&home, &s), "drawn layout must be stale after height growth");

        super::mark_layout_drawn(&home, &s);
        // Clearing mac_offer shifts grid_y back up by 90 pt.
        assert!(super::take_mac_offer(&mut home, &mut s, None));
        assert!(!super::layout_matches_canvas(&home, &s), "drawn layout must be stale after mac_offer clears");

        super::mark_layout_drawn(&home, &s);
        // Adding a new app invalidates layout signature even without banner changes.
        s.apps.push(ui::App { name: "pomodoro".into(), title: "Pomodoro".into() });
        home.arrange(&s.apps);
        assert!(!super::layout_matches_canvas(&home, &s));
    }

    #[test]
    fn filter_dismissed_offer_suppresses_inflight_poll_and_allows_new_offer() {
        let mut dismissed = Some((String::from("off-1"), String::from("Pomodoro"), std::time::Instant::now()));
        let mut same = super::mac_offer::Offer::parse_setting("app|installing|20|Pomodoro").unwrap();
        same.offer_id = "off-1".into();
        assert!(super::filter_dismissed_offer(Some(same), &mut dismissed).is_none());

        let mut newer = super::mac_offer::Offer::parse_setting("app|ready|0|Timer").unwrap();
        newer.offer_id = "off-2".into();
        let kept = super::filter_dismissed_offer(Some(newer), &mut dismissed);
        assert_eq!(kept.as_ref().map(|o| o.offer_id.as_str()), Some("off-2"));
        assert!(dismissed.is_none());
    }

    #[test]
    fn a_pressed_tile_stays_the_same_app_as_others_come_and_go() {
        let apps = |names: &[&str]| names.iter().map(|n| ui::App { name: n.to_string(), title: n.to_string() }).collect::<Vec<_>>();
        let (was, now) = (apps(&["missions", "a", "b"]), apps(&["missions", "new", "a"]));
        assert_eq!([0, 1, 2, ui::AGENT_KEY].map(|i| super::still_the_tile(i, &was, &now)), [Some(0), Some(2), None, Some(ui::AGENT_KEY)]);
    }

    #[test]
    fn a_card_that_just_slid_under_the_finger_is_not_pressed() {
        let t = std::time::Instant::now();
        let late = t + super::SLID_FOR;
        for i in [0, 7, ui::UPDATE, ui::MAC_OFFER, ui::MAC_OFFER_DISMISS, ui::BUILD] {
            assert!(super::slid_under(i, Some(t), None, t) && super::slid_under(i, Some(t), None, late - std::time::Duration::from_millis(1)));
            assert!(!super::slid_under(i, Some(t), None, late) && !super::slid_under(i, None, None, t));
        }
        // what stands over the tiles did not move
        for i in [ui::AGENT_KEY, ui::AGENT_MIC, ui::LOCK, ui::SETUP, super::bento::SEARCH, super::bento::ASK, super::bento::CLEAR] {
            assert!(!super::slid_under(i, Some(t), None, t));
            // but a sheet that closed by itself had its keys over it
            assert!(super::slid_under(i, None, Some(t), t) && !super::slid_under(i, None, Some(t), late));
        }
    }

    #[test]
    fn a_system_just_kept_is_not_shown_as_being_tried() {
        let offer = |setting: &str, id: &str| super::mac_offer::Offer { offer_id: id.into(), ..super::mac_offer::Offer::parse_setting(setting).unwrap() };
        assert!(super::still_trying(&offer("os|trying|100|Mine", "o1"), Some("o1")));
        assert!(!super::still_trying(&offer("os|trying|100|Mine", "o1"), None));
        assert!(!super::still_trying(&offer("os|trying|100|Mine", "o2"), Some("o1")));
        assert!(!super::still_trying(&offer("os|trying|100|Mine", ""), Some("")));
        assert!(!super::still_trying(&offer("os|ready|0|Mine", "o1"), Some("o1")), "offered anew");
    }

    #[test]
    fn disjoint_partial_redraw_in_top_edge_does_not_bake_it_into_clean() {
        let _look = violet::faceplate::look::hold_worn();
        let s = state(0);
        let mut home = super::bento::Home::new();
        home.scroll = 120.0;
        let mut c = violet::Canvas::new(violet::W, violet::H);
        // Paint a high-contrast sharp pattern in the top edge so the edge visibly changes pixels.
        for y in 0..240 {
            for x in 0..violet::W {
                c.px[y * violet::W + x] = if (x / 8 + y / 8) % 2 == 0 { 0xFF10_1010 } else { 0xFFF0_F0F0 };
            }
        }
        let sharp_snapshot = c.px[..240 * violet::W].to_vec();
        let bounds = c.bounds();
        super::glaze(&mut c, bounds, &home, &s);

        // Simulate two disjoint partial redraws: one in the top right of the edge, one lower-left.
        // Without `unblur_if_touched`, `dirty = r_top_right.union(r_bottom_left)` spans the
        // untouched top-left of the edge and bakes its pixels into `EDGE.clean`.
        let r_top_right = violet::Rect::new(500, 10, 650, 90);
        let r_bottom_left = violet::Rect::new(20, 400, 200, 520);
        super::unblur_if_touched(&mut c, r_top_right);
        c.fill(r_top_right, 0xFF38_B2AC);
        super::unblur_if_touched(&mut c, r_bottom_left);
        c.fill(r_bottom_left, 0xFF38_B2AC);
        let dirty = r_top_right.union(r_bottom_left);
        super::glaze(&mut c, dirty, &home, &s);

        // Taken off for a scroll: untouched top-left pixels (x=20..400, y=10..90) must remain 100% sharp!
        super::unblur(&mut c);
        for y in 10..90 {
            for x in 20..400 {
                let idx = y * violet::W + x;
                assert_eq!(c.px[idx], sharp_snapshot[idx], "top-edge pixel ({x},{y}) was corrupted by the edge during disjoint partial redraw");
            }
        }
    }

    /// What can change on Home while nobody draws it: it is drawn before it is seen again. (Until 25 December Home drew itself whole at
    /// every return, because its names always counted as new, and none of this showed.)
    #[test]
    fn what_changed_while_nobody_drew_is_seen() {
        use violet::faceplate::building::{Build, Stage};
        let _look = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::settings_from(&[("form", "studio")]));
        let mut s = state(0);
        s.apps = ["missions", "store", "ladybird"].map(|n| ui::App { name: n.into(), title: n.into() }).to_vec();
        let mut home = super::bento::Home::new();
        home.layout = crate::edit::Layout::default();
        home.layout.new_apps.insert("ladybird".into());
        home.arrange(&s.apps);
        let drawn = |home: &super::bento::Home, s: &ui::State| {
            assert!(!super::layout_matches_canvas(home, s) && !super::layout_matches_except_scroll(home, s));
            super::mark_layout_drawn(home, s);
            assert!(super::layout_matches_canvas(home, s) && super::layout_matches_except_scroll(home, s));
        };
        home.scroll = 1.0;
        drawn(&home, &s);
        // a new application was opened (from search, where its tile takes no press): it is new no more
        home.layout.new_apps.remove("ladybird");
        drawn(&home, &s);
        // a build began and went on, an update is there, the Mac offers something
        s.build = Some(Build { title: "Tide Table".into(), stage: Stage::Building, share: Some(20) });
        drawn(&home, &s);
        s.build.as_mut().unwrap().share = Some(40);
        drawn(&home, &s);
        s.update = Some(super::update_card::Banner::Available(90));
        drawn(&home, &s);
        s.mac_offer = super::mac_offer::Offer::parse_setting("app|ready|0|Timer");
        drawn(&home, &s);
        // (scrolled, its pixels can be copied)
        home.scroll = 40.0;
        assert!(!super::layout_matches_canvas(&home, &s) && super::layout_matches_except_scroll(&home, &s));
    }

    #[test]
    fn home_visual_snapshot_detects_sizes_names_badges_recent_games_and_look_diffs() {
        let _look = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::settings_from(&[("form", "studio")]));
        let mut s = state(0);
        s.apps = vec![
            ui::App { name: "missions".into(), title: "Missions".into() },
            ui::App { name: "store".into(), title: "Store".into() },
            ui::App { name: "ladybird".into(), title: "Browser".into() },
        ];
        let mut home = super::bento::Home::new();
        home.layout = crate::edit::Layout::default();
        home.arrange(&s.apps);
        let base = super::HomeVisualSnapshot::of(&home, &s);
        assert!(!base.differs_from(&home, &s, false));

        // 1. Tile size change (while `s.apps` stays identical).
        home.layout.sizes.insert("ladybird".into(), super::bento::TileSize::Full);
        assert!(base.differs_from(&home, &s, false));
        home.layout.sizes.clear();

        // 2. Custom tile rename (`fp.names.*`) change (while `s.apps` stays identical).
        home.layout.names.insert("ladybird".into(), "Fast Web".into());
        assert!(base.differs_from(&home, &s, false));
        home.layout.names.clear();

        // 3. New badge / recent / Arcade games / index / look change.
        home.layout.new_apps.insert("ladybird".into());
        assert!(base.differs_from(&home, &s, false));
        home.layout.new_apps.clear();

        home.layout.recent.push("ladybird".into());
        assert!(base.differs_from(&home, &s, false));
        home.layout.recent.clear();

        home.layout.games.push("chess".into());
        assert!(base.differs_from(&home, &s, false));
        home.layout.games.clear();

        home.index = !home.index;
        assert!(base.differs_from(&home, &s, false));
        home.index = !home.index;

        assert!(base.differs_from(&home, &s, true));

        // 4. Custom rename publication invalidates both `pull::results_sig` and `pull::tiles_sig` and `LayoutSig`.
        super::mark_layout_drawn(&home, &s);
        let r_sig_before = super::pull::results_sig(&home, &s);
        let t_sig_before = super::pull::tiles_sig(&home, &s);
        home.layout.names.insert("ladybird".into(), "Web".into());
        home.layout.publish_names();
        assert_ne!(super::pull::results_sig(&home, &s), r_sig_before);
        assert_ne!(super::pull::tiles_sig(&home, &s), t_sig_before);
        assert!(!super::layout_matches_canvas(&home, &s));
    }

    #[test]
    fn deferred_layout_reload_flushes_when_normal_drag_ends_and_rearranges_tiles() {
        let _look = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::settings_from(&[("form", "studio")]));
        // Notes is visible in Studio on both the phone (including Linux host tests)
        // and the Mac. Internal image apps such as Ladybird are filtered on phones.
        let installed = vec![
            ui::App { name: "missions".into(), title: "Missions".into() },
            ui::App { name: "store".into(), title: "Store".into() },
            ui::App { name: "notes".into(), title: "Notes".into() },
        ];
        let mut s = state(0);
        s.apps = installed.clone();
        let mut home = super::bento::Home::new();
        home.layout = crate::edit::Layout::default();
        home.arrange(&s.apps);
        let fonts = violet::Fonts::faceplate();
        let mut art = ui::Art::new();
        let mut landing = None;
        let mut stage = super::stage::Stage::default();

        // While dragging (`!editing, has_drag == true`), reload is deferred.
        assert!(super::should_defer_layout_reload(false, true));
        assert!(super::should_defer_layout_reload(true, false));
        // Once normal `TOUCH_UP` clears `drag` (`!editing, has_drag == false`), reload runs immediately.
        assert!(!super::should_defer_layout_reload(false, false));

        let mut synced = crate::edit::Layout::default();
        synced.sizes.insert("notes".into(), super::bento::TileSize::Full);
        let changed = super::apply_reloaded_layout(
            &mut home,
            &mut s,
            &installed,
            0,
            &mut art,
            &fonts,
            &mut landing,
            &mut stage,
            synced,
            true,
            &mut |layout, _| {
                layout.names.insert("notes".into(), "My Notes".into());
                layout.publish_names();
            },
        );
        assert!(changed);
        assert_eq!(home.layout.sizes.get("notes"), Some(&super::bento::TileSize::Full));
        let wide = |name: &str| s.apps.iter().position(|a| a.name == name).and_then(|i| home.tile_rect(i)).map(|r| r.width());
        assert_eq!((wide("notes"), wide("store")), (Some(672), Some(332)), "how wide a tile is comes with the rest");
        assert_eq!(crate::edit::renamed("notes").as_deref(), Some("My Notes"));
    }

    #[test]
    fn failed_open_releases_press_and_ok_runs_used_and_haptic_after_sys() {
        let _look = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::settings_from(&[]));
        let mut s = state(0);
        s.apps = vec![
            ui::App { name: "settings".into(), title: "Settings".into() },
            ui::App { name: format!("{}music", crate::edit::SUGGEST), title: "Music".into() },
        ];
        let mut home = super::bento::Home::new();
        home.layout = crate::edit::Layout::default();
        home.arrange(&s.apps);

        // Defer `p.release()` ONLY on non-searching real app-tile launches.
        assert!(super::should_defer_press_release(false, Some(0), Some(0), &s.apps));
        assert!(!super::should_defer_press_release(true, Some(0), Some(0), &s.apps));
        assert!(!super::should_defer_press_release(false, Some(0), Some(1), &s.apps));
        assert!(!super::should_defer_press_release(false, Some(1), Some(1), &s.apps));
        assert!(!super::should_defer_press_release(false, Some(ui::SETUP), Some(ui::SETUP), &s.apps));

        // Failed `open` must release `Press` (`!press.down`) and not mark the app used.
        let mut stage = super::stage::Stage::default();
        s.pressed = Some(0);
        let mut press = super::press::Press::start_in(&home, &s, 0, 1.0, 0.0, &mut stage);
        s.pressed = None;
        assert!(press.as_ref().is_some_and(|p| p.down));
        let mut haptics = Vec::new();
        let res = super::launch_app_tile_with(
            &mut home,
            &s,
            &mut press,
            0,
            "settings",
            "/apps/settings",
            &mut |_| "error not found".to_string(),
            &mut |h| haptics.push(h.to_string()),
        );
        assert!(res.is_err());
        assert!(press.as_ref().is_some_and(|p| !p.down), "failed open must release Press");
        assert!(home.layout.recent.is_empty(), "failed open must not mark layout.used()");
        assert!(haptics.is_empty(), "failed open must not emit press haptic");

        // Successful `open` runs `sys(open ...)` BEFORE `layout.used()` and `haptic("press")`,
        // and freezes `Press` so Home stops presenting `press` frames during cold launch.
        s.pressed = Some(0);
        let mut press = super::press::Press::start_in(&home, &s, 0, 1.0, 0.0, &mut stage);
        s.pressed = None;
        assert!(press.as_ref().is_some_and(|p| p.down && p.moving()));
        let events = std::cell::RefCell::new(Vec::new());
        let res = super::launch_app_tile_with(
            &mut home,
            &s,
            &mut press,
            0,
            "settings",
            "/apps/settings",
            &mut |cmd| {
                assert!(cmd.starts_with("open /apps/settings"));
                events.borrow_mut().push("sys");
                "ok".to_string()
            },
            &mut |h| {
                assert_eq!(h, "press");
                events.borrow_mut().push("haptic");
            },
        );
        assert!(res.is_ok());
        assert_eq!(*events.borrow(), vec!["sys", "haptic"]);
        assert_eq!(home.layout.recent.first().map(String::as_str), Some("settings"));
        assert!(
            press.as_ref().is_some_and(|p| p.down && !p.moving() && !p.over()),
            "successful open must freeze Press so Home stops presenting during cold launch",
        );
    }
}
