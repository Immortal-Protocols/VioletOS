//! The Arcade (Faceplate round 25, os/apps/arcade.js): where the games live.
//!
//!   the games     Home's own tiles (home/src/tile.rs): the game played last across the full
//!                 width (4 × 2), the others half as wide (2 × 2). A touch opens the game
//!   hold a game   the tiles tremble as on Home (home/src/tremble.rs) and each carries one key
//!                 in its corner, where Home's size key is: a plus, "Add to Home". Touched, the
//!                 game also has a tile on Home (`homeGames`, home/src/games.rs), the key is
//!                 strong with a check and a notice says so; touched again it is taken off
//!                 Home. Done, or a touch beside the tiles, ends it
//!   make a game   the key at the foot, in the accent: the agent is asked (in Studio the key that
//!                 hands work to the agent: black, the agent's ring turning beside its word)
//!
//! Home's tiles, its tremble and the list of games are Home's files, taken in here as they are.
//!
//! (9 Dec, faceplate 04ab946, the owner: "the Arcade app is still looking weird, redesign it";
//! owner-arcade, owner-arcade-held) In Studio the Arcade is built as Music and the Store are: its
//! name, the number of games as the page's figure and the one played last under it; that game as
//! one card 172 high (Last played, its name, its picture at the bottom left, a black Play); "All
//! games" and their count; every game a row of the list's size (86, 4 apart): its picture, its
//! name, a line about it and a grey Play capsule. Held, the rows tremble and the capsule says Add
//! to Home (grey) or On Home (black). All of it scrolls, under the foot's soft edge.
//!
//! (9 Dec, the owner: "if you open the Arcade there's a glitch where the Make a game button
//! glitches and flashes, and some of the stuff on screen also flashes") The runtime reads an
//! app's surface at any moment: every frame of the opening movement samples it
//! (runtime/open/device.rs `render_motion`), and a present waiting for the panel copies it later.
//! The Arcade drew straight into it, the page's white laid over everything first and the key at
//! the foot last, and in Studio it drew the whole page again on every frame of its first second
//! for the pictures' films: the opening caught frames with no key and pictures half there. Now
//! the screen is drawn apart and put into the surface only where it changed (as Home does, its
//! land.rs `settle`), and in Studio the pictures stand at rest as the design's do (bare
//! `fp-dots`: they play only under a finger), so the first frame is the final one.
#[path = "../../home/src/games.rs"]
mod games;
#[path = "../../home/src/tile.rs"]
mod tile;
#[path = "../../home/src/tremble.rs"]
mod tremble;
// (8 Dec) Studio's parts of the Store's first page (a page's name, the figure, the capsules, the fade
// above the foot), taken in here as they are.
#[allow(dead_code)]
#[path = "../../store/src/studio.rs"]
mod studio;

use std::time::{Duration, Instant};
use violet::{
    device,
    faceplate::{
        self as fp, look,
        parts::{self, Tone, FULL, H},
        scroll::Scroller,
        spring::Glide,
        tokens::{gesture, layout, size, space},
        Typography,
    },
    keyboard, Canvas, Rect, Screen,
};

/// The game played last first, kept in the Arcade's own /data (`recentGames`).
const RECENT: &str = "/data/arcade.recent";
const RECENT_MAX: usize = 8;
/// What the agent is asked by "Make a game".
const MAKE: &str = "Make me a new game";
/// (9 Dec, faceplate 3c69650) In Studio Make a game hands work to the agent: the agent's ring turns
/// calmly at the left of its word (os-ring mode hand, 28 across, 10 from the word), as in Build with
/// Violet; drawn again in its own box a few times a second less than the panel (as Missions' key).
const RING: f32 = 28.0;
const RING_EVERY: Duration = Duration::from_millis(33);
/// The word of the key at the foot.
const MAKE_WORD: &str = "Make a game";
/// How long the notice "is on Home as well" stands.
const NOTICE: Duration = Duration::from_millis(1800);
/// A column of the grid (Home's: four columns, 4 apart).
const STEP: f32 = (FULL + layout::SEAM) / 4.0;

// ---------------------------------------------------------------- where everything stands

/// Where the tiles begin: 16 under the title (`fp-display flush`). In Studio the whole page
/// scrolls, its name and figure with it: the window is the screen down to the foot.
fn top() -> f32 {
    if studio_on() {
        return 0.0;
    }
    parts::head_foot(false, 0.0)
}

/// (8 Dec) Studio is the design in use: the Arcade is drawn as owner-arcade measures it.
fn studio_on() -> bool {
    fp::studio::on()
}

/// The key at the foot: its top and its height (a module, over the safe foot).
fn deck() -> (f32, f32) {
    if studio_on() {
        return (H - studio::FOOT - studio::KEY_H, studio::KEY_H);
    }
    let h = keyboard::key_height(look().key, 0.0);
    (H - keyboard::foot(0.0) - h, h)
}

/// The window the tiles scroll in: from under the title to a seam over the key at the foot.
fn window() -> (f32, f32) {
    if studio_on() {
        return (top(), deck().0 - studio::FADE_GAP);
    }
    (top(), deck().0 - layout::SEAM)
}

/// The place of game `i` in the grid of four columns: the first across the width, the
/// others half as wide, two by two. (column, row, columns, rows)
fn cell(i: usize) -> (usize, usize, usize, usize) {
    if i == 0 {
        (0, 0, 4, 2)
    } else {
        let k = i - 1;
        ((k % 2) * 2, 2 + (k / 2) * 2, 2, 2)
    }
}

// ---------------------------------------------------------------- Studio's page (owner-arcade)

/// The card of the game played last (`.ag-last`): 172 high under the head; its words 20 down and
/// 24 in, its picture 64 at the bottom left, its Play (44 high, at least 76 wide, 20 round its
/// word, black) 20 in from its bottom right corner.
const LAST_TOP: f32 = 276.0;
const LAST_H: f32 = 172.0;
const LAST_PIC: f32 = 64.0;
const PLAY_H: f32 = 44.0;
const PLAY_MIN: f32 = 76.0;
const PLAY_PAD: f32 = 20.0;
/// A game's row (`.ag-row`): 86 high, 4 apart; its picture 32 at 20 in, its words 80 from the
/// screen's edge (the picture's column of 34 and 14), its capsule 16 from the row's end.
const ROW_H: f32 = 86.0;
const ROW_PIC: f32 = 32.0;
const ROW_WORDS: f32 = 80.0;
const ROW_GAP: f32 = 14.0;
const CAP_TOP: f32 = (ROW_H - studio::PILL_H) / 2.0;
/// Under the last row: the list's own 24, `fp-display`'s 24 and the window's 32 in Studio (the
/// design's page of two games scrolls by 38: measured in the browser, 9 Dec).
const PAGE_END: f32 = 24.0 + 24.0 + 32.0;
/// Inks as they stand on their ground (the canvas prints words opaque): black at 56 % on the
/// tile, black at 44 % on the white.
const SOFT_ON_TILE: violet::Color = 0xFF6A6A6A;
const FAINT_ON_WHITE: violet::Color = 0xFF8F8F8F;
/// What each game is, in a line (arcade.js `ABOUT`); a game the agent made says so.
fn about(id: &str) -> &'static str {
    match id {
        "chess" => "Against a friend or the phone",
        "meld" => "Drop the spheres, meld them",
        _ => "Made by the agent",
    }
}

/// "All games" and its count: 20 under the card (or under the head when there is no game).
fn group_top(n: usize) -> f32 {
    if n > 0 { LAST_TOP + LAST_H + studio::GAP + studio::GROUP_ABOVE } else { LAST_TOP + studio::GROUP_ABOVE }
}

/// Game `i`'s row with the page scrolled by `scroll` (x, y, width, height).
fn row_frame(n: usize, i: usize, scroll: f32) -> (f32, f32, f32, f32) {
    let first = group_top(n) + studio::LINE + studio::GROUP_BELOW + studio::GAP;
    (studio::X, first + i as f32 * (ROW_H + studio::GAP) - scroll, studio::W, ROW_H)
}

/// The card of the game played last.
fn last_frame(scroll: f32) -> (f32, f32, f32, f32) {
    (studio::X, LAST_TOP - scroll, studio::W, LAST_H)
}

/// The capsule of a row: Play at rest; held, Add to Home or On Home. Its right end 16 from the
/// row's, as wide as its word and 14 round it (the Store's `pill`).
fn cap_word(editing: bool, on: bool) -> &'static str {
    match (editing, on) {
        (false, _) => "Play",
        (true, false) => "Add to Home",
        (true, true) => "On Home",
    }
}

/// How high the page of `n` games is.
fn studio_content(n: usize) -> f32 {
    let (_, y, _, h) = row_frame(n, n.saturating_sub(1), 0.0);
    if n == 0 { group_top(0) + studio::LINE + PAGE_END } else { y + h + PAGE_END }
}

/// How high the tiles of `n` games are, with the 24 under them.
fn content(n: usize) -> f32 {
    if studio_on() {
        return studio_content(n);
    }
    if n == 0 {
        return 0.0;
    }
    let rows = 2 + 2 * (n - 1).div_ceil(2);
    rows as f32 * STEP - layout::SEAM + space::S24
}

/// Game `i`'s tile with the list scrolled by `scroll` (logical: x, y, width, height).
fn tile_frame(i: usize, scroll: f32) -> (f32, f32, f32, f32) {
    let (column, row, w, h) = cell(i);
    (layout::MARGIN + column as f32 * STEP, top() + row as f32 * STEP - scroll, w as f32 * STEP - layout::SEAM, h as f32 * STEP - layout::SEAM)
}

/// The key in the corner of a tile in edit mode: 32 square, 8 inside its top right corner.
fn key_frame(i: usize, scroll: f32) -> (f32, f32, f32, f32) {
    let (x, y, w, _) = tile_frame(i, scroll);
    (x + w - space::S8 - size::CONTROL_SM, y + space::S8, size::CONTROL_SM, size::CONTROL_SM)
}

/// Edit mode's tremble is Home's (tremble.rs), and every second tile of the Arcade turns the
/// other way first and a little slower (os/apps/arcade.js: `.ar-cell:nth-child(even)` is
/// `alternate-reverse` over 0.16 s).
const EVEN_WAY_S: f64 = 0.16;

/// The turn of game `i`'s tile `t_ms` after edit mode began, in radians. In Studio every row
/// turns the same way (`.ar-editing .ag-row`, no rule for every second one); with motion reduced
/// nothing turns (`prefers-reduced-motion: reduce`).
fn turn(i: usize, t_ms: f64) -> f64 {
    if reduced() {
        return 0.0;
    }
    if studio_on() {
        return tremble::angle(i, t_ms);
    }
    if i % 2 == 1 {
        tremble::turn(i, t_ms, EVEN_WAY_S, true)
    } else {
        tremble::angle(i, t_ms)
    }
}

/// Motion reduced (Settings): the held rows stand still.
fn reduced() -> bool {
    fp::look().settings.is("reduce", "on")
}

fn inside((x, y, w, h): (f32, f32, f32, f32), px: f32, py: f32, grow: f32) -> bool {
    px >= x - grow && px < x + w + grow && py >= y - grow && py < y + h + grow
}

// ---------------------------------------------------------------- the games

#[derive(Clone, Debug, PartialEq)]
struct Game {
    id: String,
    name: String,
}

/// The games on the handset, from its catalogue ("name<TAB>title" lines): the game played
/// last first, then the others in the order of games.rs.
fn games_of(listing: &str, recent: &[String]) -> Vec<Game> {
    let mut found: Vec<Game> = Vec::new();
    for line in listing.lines() {
        let Some((id, title)) = line.split_once('\t') else { continue };
        let id = id.trim();
        if games::is_game(id) && !found.iter().any(|g| g.id == id) {
            found.push(Game { id: id.to_string(), name: games::name(id).unwrap_or(title.trim()).to_string() });
        }
    }
    found.sort_by_key(|g| (recent.iter().position(|r| *r == g.id).unwrap_or(usize::MAX), games::rank(&g.id)));
    found
}

/// `recent` with `id` played now.
fn played(recent: &[String], id: &str) -> Vec<String> {
    std::iter::once(id.to_string()).chain(recent.iter().filter(|r| *r != id).cloned()).take(RECENT_MAX).collect()
}

fn read_recent() -> Vec<String> {
    std::fs::read_to_string(RECENT).unwrap_or_default().lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect()
}

// ---------------------------------------------------------------- the screen

#[derive(Clone, Copy, Debug, PartialEq)]
enum Hit {
    Game(usize),
    /// (Studio) the card of the game played last: it plays it
    Last,
    /// the key in a tile's corner (edit mode)
    Key(usize),
    /// the key at the foot: Make a game, or Done
    Foot,
}

struct Down {
    x: f32,
    y: f32,
    at: Instant,
    dragging: bool,
    /// held long enough to edit: its lift does nothing
    held: bool,
    /// It came down in the tiles' window: only such a touch moves the list. (One that began on
    /// the key at the foot never told the list where it came down: it would move it from
    /// where an earlier touch came down, a jump past its end.)
    on_list: bool,
}

struct Notice {
    heading: String,
    message: &'static str,
    until: Instant,
    /// How far it has come out of the island: 0 above the screen, 1 in its place. It comes
    /// and goes on the one movement of round 27 (`spring::Glide`).
    drop: Glide,
    leaving: bool,
}

impl Notice {
    /// Where its box stands now (logical px).
    fn top(&self) -> f32 {
        parts::NOTICE_TOP - (1.0 - self.drop.value) * (parts::NOTICE_TOP + parts::NOTICE_HIGH)
    }
}

struct Arcade {
    f: Typography,
    games: Vec<Game>,
    recent: Vec<String>,
    on_home: Vec<String>,
    scroll: Scroller,
    editing: bool,
    /// when edit mode began (the tremble's own time)
    edit_began: Instant,
    pressed: Option<Hit>,
    /// How far the key at the foot has gone down: on the spring `press`, down under the
    /// finger and back after it (fp-button, gesture.js `pressable`), not in one frame.
    presses: parts::Presses,
    down: Option<Down>,
    notice: Option<Notice>,
    /// when the Arcade came to the front: the pictures' films play once from then
    shown: Instant,
    /// when the Arcade started: the time Make a game's ring turns on, which goes on unbroken when
    /// it comes to the front again (its arc does not jump back to where it began)
    began: Instant,
    stamp: u64,
    /// edit mode's screen without the tremble (each frame turns its tiles): one buffer for as
    /// long as edit mode lasts, drawn again only when `stale`
    flat: Option<Canvas>,
    stale: bool,
}

impl Arcade {
    fn new() -> Self {
        let (a, b) = window();
        Self {
            f: Typography::load(),
            games: Vec::new(),
            recent: Vec::new(),
            on_home: Vec::new(),
            scroll: Scroller::new(b - a, 0.0),
            editing: false,
            edit_began: Instant::now(),
            pressed: None,
            presses: parts::Presses::default(),
            down: None,
            notice: None,
            shown: Instant::now(),
            began: Instant::now(),
            stamp: 0,
            flat: None,
            stale: true,
        }
    }

    /// Everything read anew: the games on the handset, the one played last, those on Home.
    fn read(&mut self) {
        self.recent = read_recent();
        self.games = games_of(&std::fs::read_to_string("/apps/.home").unwrap_or_default(), &self.recent);
        self.on_home = games::read();
        let (a, b) = window();
        self.scroll.resize(b - a, self.reach());
        self.stale = true;
    }

    fn reach(&self) -> f32 {
        let (a, b) = window();
        (content(self.games.len()) - (b - a)).max(0.0)
    }

    /// (Studio) The capsule of game `i`'s row with the page scrolled by `scroll`.
    fn cap_frame(&self, i: usize, scroll: f32) -> (f32, f32, f32, f32) {
        let (x, y, w, _) = row_frame(self.games.len(), i, scroll);
        let on = self.games.get(i).is_some_and(|g| self.on_home.contains(&g.id));
        let cw = studio::pill_w(&self.f, cap_word(self.editing, on));
        (x + w - studio::PILL_END - cw, y + CAP_TOP, cw, studio::PILL_H)
    }

    fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        let (dy, dh) = deck();
        if inside((layout::MARGIN, dy, FULL, dh), x, y, 0.0) {
            return Some(Hit::Foot);
        }
        let (a, b) = window();
        if y < a || y >= b {
            return None;
        }
        let at = self.scroll.offset();
        if studio_on() {
            let n = self.games.len();
            if self.editing {
                // the capsule's touch reaches 8 further on every side
                if let Some(i) = (0..n).find(|&i| inside(self.cap_frame(i, at), x, y, space::S8)) {
                    return Some(Hit::Key(i));
                }
            }
            if n > 0 && inside(last_frame(at), x, y, 0.0) {
                return Some(Hit::Last);
            }
            return (0..n).find(|&i| inside(row_frame(n, i, at), x, y, 0.0)).map(Hit::Game);
        }
        if self.editing {
            // the key's touch reaches 8 further on every side
            if let Some(i) = (0..self.games.len()).find(|&i| inside(key_frame(i, at), x, y, space::S8)) {
                return Some(Hit::Key(i));
            }
        }
        (0..self.games.len()).find(|&i| inside(tile_frame(i, at), x, y, 0.0)).map(Hit::Game)
    }

    fn edit(&mut self, on: bool) {
        if self.editing != on {
            self.editing = on;
            // edit mode begins with a commit and ends with a tick (arcade.js `edit`)
            fp::feel::haptic(if on { "commit" } else { "tick" });
            self.edit_began = Instant::now();
            self.stale = true;
            if !on {
                // (the still screen's buffer is let go with edit mode)
                self.flat = None;
            }
        }
    }

    /// The key in a game's corner: the game has a tile on Home, or has none any more.
    fn toggle(&mut self, i: usize) {
        let Some(game) = self.games.get(i) else { return };
        let on = !self.on_home.contains(&game.id);
        let next = games::with(&self.on_home, &game.id, on);
        if !games::write(&next) {
            println!("arcade: {} could not be kept on Home", game.id);
            return;
        }
        self.on_home = next;
        self.stale = true;
        // a game put on Home is a success; taken off, a tick
        fp::feel::haptic(if on { "success" } else { "tick" });
        // a notice already out stays where it is and says the new thing; else it comes out
        let now = Instant::now();
        let mut drop = self.notice.take().map_or(Glide::at(0.0), |n| n.drop);
        drop.to(1.0, true, 0.0, now);
        self.notice = Some(Notice { heading: game.name.clone(), message: if on { "is on Home as well" } else { "is off Home" }, until: now + NOTICE, drop, leaving: false });
        println!("arcade: {} {}", game.id, if on { "on Home" } else { "off Home" });
    }

    fn act(&mut self, hit: Hit) {
        match hit {
            Hit::Key(i) => self.toggle(i),
            Hit::Foot if self.editing => self.edit(false),
            Hit::Foot => {
                if let Err(err) = fp::ask_agent(MAKE) {
                    println!("arcade: the agent: {err}");
                }
            }
            Hit::Game(_) | Hit::Last if self.editing => {}
            Hit::Last => self.act(Hit::Game(0)),
            Hit::Game(i) => {
                let Some(game) = self.games.get(i) else { return };
                // the game played last is the wide one, the next time the Arcade is shown
                self.recent = played(&self.recent, &game.id);
                if let Err(err) = std::fs::write(RECENT, self.recent.join("\n") + "\n") {
                    println!("arcade: recent: {err}");
                }
                println!("arcade: opening {}", game.id);
                if let Err(err) = fp::request_open(&game.id) {
                    println!("arcade: open {}: {err}", game.id);
                }
            }
        }
        self.stale = true;
    }

    fn touch(&mut self, kind: u16, px: i32, py: i32) -> bool {
        let (x, y) = (px as f32 / fp::SCALE, py as f32 / fp::SCALE);
        let now = Instant::now();
        let t_us = fp::scroll::stamp(self.stamp, now);
        match kind {
            device::TOUCH_DOWN => {
                let (a, b) = window();
                self.scroll.resize(b - a, self.reach());
                if !self.scroll.moving() {
                    let at = self.scroll.offset();
                    self.scroll.set(at);
                }
                // tiles still moving are caught where they are: that touch presses nothing
                let on_list = y >= a && y < b;
                let caught = on_list && self.scroll.down(y, t_us, now);
                self.down = Some(Down { x, y, at: now, dragging: caught, held: false, on_list });
                // (in edit mode a touch on a tile does not open it, nor press it)
                self.pressed = if caught { None } else { self.hit(x, y).filter(|h| !(self.editing && matches!(h, Hit::Game(_) | Hit::Last))) };
                // the key at the foot (Done, strong; Make a game, accent) is felt as it goes down
                if self.pressed == Some(Hit::Foot) {
                    fp::feel::key_down(if self.editing { Tone::Strong } else { Tone::Accent }, false);
                }
                self.stale = true;
                true
            }
            device::TOUCH_MOVE => {
                let Some(d) = self.down.as_mut() else { return false };
                if d.held {
                    return false;
                }
                if d.dragging || (y - d.y).abs() > gesture::SLOP || (x - d.x).abs() > gesture::SLOP {
                    d.dragging = true;
                    let was = self.pressed.take();
                    // (a finger that came down outside the window slides off what it pressed
                    // and moves nothing)
                    let on_list = d.on_list;
                    if on_list {
                        self.scroll.moved(y, t_us);
                    }
                    // (edit mode's still screen is drawn again only when something on it
                    // changed: not for each move of a finger that moves nothing)
                    if on_list || was.is_some() {
                        self.stale = true;
                    }
                    return was.is_some() || (on_list && self.reach() > 0.0);
                }
                if d.on_list {
                    self.scroll.sample(y, t_us);
                }
                false
            }
            device::TOUCH_UP => {
                let Some(d) = self.down.take() else { return false };
                self.stale = true;
                if d.held {
                    self.pressed = None;
                    return true;
                }
                if d.dragging {
                    // (a list still running on is left to run: a finger off the window did not
                    // catch it)
                    if d.on_list {
                        self.scroll.up(t_us, now);
                    }
                    self.pressed = None;
                    return true;
                }
                self.scroll.cancel(now);
                let pressed = self.pressed.take();
                match (pressed, self.hit(x, y)) {
                    (Some(p), Some(h)) if p == h => self.act(p),
                    // a touch beside the tiles ends edit mode
                    (None, None) if self.editing => self.edit(false),
                    // (Studio, arcade.js) held, a touch on a row or on the card (anything but a
                    // capsule or Done) ends it as well
                    (None, Some(Hit::Game(_) | Hit::Last)) if self.editing && studio_on() => self.edit(false),
                    _ => {}
                }
                true
            }
            _ => false,
        }
    }

    /// A finger held on a game long enough: edit mode. True when it began.
    fn hold(&mut self) -> bool {
        if self.hold_due() != Some(Duration::ZERO) {
            return false;
        }
        if let Some(d) = self.down.as_mut() {
            d.held = true;
        }
        self.pressed = None;
        self.edit(true);
        println!("arcade: editing");
        true
    }

    /// How long until the finger now down on a game is held long enough.
    fn hold_due(&self) -> Option<Duration> {
        let d = self.down.as_ref().filter(|d| !d.held && !d.dragging && !self.editing && matches!(self.pressed, Some(Hit::Game(_))))?;
        Some(Duration::from_millis(gesture::LONG_PRESS as u64).saturating_sub(d.at.elapsed()))
    }

    /// The pictures' films play once after the Arcade is shown, a tile 60 ms after the one before.
    /// (9 Dec) In Studio the pictures are the design's bare `fp-dots` (arcade.js `.ag`), which stand
    /// at rest: their film plays only under a finger on the picture itself, never as the page opens.
    /// (They played here as Home's tiles do: each picture went from whole to its first stroke and drew
    /// itself again, the page drawn whole on every step of it while the Arcade opened.)
    fn frames(&self) -> Vec<usize> {
        if studio_on() {
            return vec![0; self.games.len()];
        }
        let ms = self.shown.elapsed().as_secs_f64() * 1000.0;
        self.games.iter().enumerate().map(|(i, g)| fp::film_frame_with(&g.id, ms - 60.0 * i as f64, false, 0.0)).collect()
    }

    fn moving(&self) -> bool {
        self.presses.moving() || (self.editing && !reduced()) || self.scroll.moving() || self.notice.is_some() || (!studio_on() && self.shown.elapsed() < Duration::from_secs(4))
    }

    /// One frame of what moves by itself. True when the screen changed.
    fn advance(&mut self, drawn: &[usize]) -> bool {
        // the instant of the frame to be drawn, on the panel's grid (diag-perf M1)
        let now = violet::frame::time();
        let mut changed = self.editing && !reduced();
        if self.presses.moving() {
            // the key at the foot on its way down or back (in edit mode the still screen it
            // stands on is drawn again)
            self.stale = true;
            changed = true;
        }
        if self.scroll.moving() {
            self.scroll.step(now);
            self.stale = true;
            changed = true;
        }
        if let Some(n) = self.notice.as_mut() {
            if !n.leaving && now >= n.until {
                // its time is up: it goes back into the island, closing
                n.leaving = true;
                n.drop.to(0.0, false, 0.0, now);
            }
            if n.drop.moving() {
                n.drop.advance(now);
                self.stale = true;
                changed = true;
            }
            if n.leaving && !n.drop.moving() {
                self.notice = None;
                self.stale = true;
                changed = true;
            }
        }
        if self.frames() != drawn {
            self.stale = true;
            changed = true;
        }
        changed
    }

    // ------------------------------------------------------------ drawing

    /// The ground, the title and the tiles, each with its key in edit mode: what trembles, and
    /// what stands still round it. (In Studio: the page without its edges, `studio_edges`.)
    fn draw_tiles(&self, cv: &mut Canvas, frames: &[usize]) {
        if studio_on() {
            return self.draw_studio(cv, frames);
        }
        parts::ground(cv);
        parts::title(cv, &self.f, "Arcade", false);
        let (a, b) = window();
        let clip = cv.clip();
        let visible = clip.intersect(fp::bounds(0.0, a, parts::W, b - a));
        // the tiles at the list's offset on whole device pixels, their words moved with them
        // (diag-look: they stepped a logical pixel at a time against their tiles)
        let at = fp::snap(self.scroll.offset());
        let shift = cv.shift_by(-fp::px(at));
        let ground = &look().ground;
        for (i, game) in self.games.iter().enumerate() {
            let (x, y, w, h) = tile_frame(i, at);
            if y + h < a || y > b {
                continue;
            }
            let (_, _, cols, rows) = cell(i);
            tile::draw(
                cv,
                &self.f,
                fp::bounds(x, y, w, h),
                (cols, rows),
                &tile::Face {
                    label: &game.name,
                    picture: &game.id,
                    frame: frames.get(i).copied().unwrap_or(0),
                    live: None,
                    pressed: self.pressed == Some(Hit::Game(i)),
                    lead: false,
                    running: false,
                    new_install: false,
                    index: false,
                    bare: false,
                },
                visible,
            );
            if self.editing {
                // the key: a plus on the ground's tone; a check on the strong tone once the
                // game is on Home; pressed, a step deeper
                let (kx, ky, kw, kh) = key_frame(i, at);
                let on = self.on_home.contains(&game.id);
                let pressed = self.pressed == Some(Hit::Key(i));
                let (fill, ink) = match (on, pressed) {
                    (true, false) => (ground.strong, ground.on_strong),
                    (true, true) => (ground.strong_pressed, ground.on_strong),
                    (false, false) => (ground.chassis, ground.ink_1),
                    (false, true) => (ground.recess, ground.ink_1),
                };
                cv.set_clip(visible);
                fp::inner(cv, fp::bounds(kx, ky, kw, kh), fill);
                fp::icon(cv, if on { "check" } else { "plus" }, kx + (kw - size::ICON_SM) / 2.0, ky + (kh - size::ICON_SM) / 2.0, size::ICON_SM, ink);
            }
        }
        cv.set_shift_y(shift);
        cv.set_clip(clip);
        // the window is cut by its round corners and nothing else (round 27: no blurred edge)
        parts::round_window(cv, layout::MARGIN, a, FULL, b - a);
    }

    /// (Studio, owner-arcade) The page as it scrolls: its name, the figure and what it counts, the
    /// card of the game played last, All games and every game's row. No edge is drawn here: what
    /// trembles is turned from this picture, and the edges go over it once (`studio_edges`).
    fn draw_studio(&self, cv: &mut Canvas, frames: &[usize]) {
        fp::studio::page(cv);
        // (9 Dec, evening, the scroll edge: faceplate 3b48da0) what scrolls runs on under the key
        // at the foot to the screen's bottom edge; the key floats over it
        let (a, b) = (window().0, H);
        let clip = cv.clip();
        cv.set_clip(clip.intersect(fp::bounds(0.0, a, parts::W, b - a)));
        let at = fp::snap(self.scroll.offset());
        // (its words move with it by whole device pixels)
        let shift = cv.shift_by(-fp::px(at));
        let f = &self.f;
        let n = self.games.len();
        f.label_mid(cv, studio::name_style(), "Arcade", 0.0, parts::W, studio::NAME_TOP - at, studio::INK);
        let counts = match self.games.first() {
            Some(last) => format!("{} · last played {}", if n == 1 { "game" } else { "games" }, last.name),
            None => "games".to_string(),
        };
        studio::figure(cv, f, &n.to_string(), &counts, at);
        let body = studio::row_style();
        if let Some(last) = self.games.first() {
            let (x, y, w, h) = last_frame(at);
            if y + h > a && y < b {
                let pressed = self.pressed == Some(Hit::Last);
                fp::studio::tile(cv, x, y, w, h, if pressed { fp::studio::PRESSED } else { fp::studio::TILE });
                let room = w - 24.0 - 20.0;
                parts::one_line(cv, f, body, "Last played", x + 24.0, y + 20.0, room, SOFT_ON_TILE);
                parts::one_line(cv, f, studio::name_style(), &last.name, x + 24.0, y + 40.0, room, studio::INK);
                fp::picture(cv, &last.id, frames.first().copied().unwrap_or(0), x + 24.0, y + h - 20.0 - LAST_PIC, LAST_PIC, (fp::Hold::Start, fp::Hold::End), fp::studio::INK, None);
                // its Play: black, 44 high, 20 in from the card's bottom right corner
                let pw = (f.width(body, "Play") + 2.0 * PLAY_PAD).max(PLAY_MIN);
                let (px, py) = (x + w - 20.0 - pw, y + h - 20.0 - PLAY_H);
                cv.round_rect(fp::studio::rect(px, py, pw, PLAY_H), PLAY_H / 2.0 * fp::SCALE, if pressed { fp::studio::KEY_PRESSED } else { fp::studio::KEY });
                f.label_mid(cv, body, "Play", px, px + pw, py + (PLAY_H - 20.0) / 2.0, fp::studio::ON_KEY);
            }
        }
        // All games, and how many
        let g = group_top(n) - at;
        f.label(cv, body, "All games", studio::X + studio::GROUP_IN, g, FAINT_ON_WHITE);
        f.label_end(cv, body, &n.to_string(), studio::X + studio::W - studio::GROUP_IN, g, FAINT_ON_WHITE);
        for (i, game) in self.games.iter().enumerate() {
            let (x, y, w, h) = row_frame(n, i, at);
            if y + h <= a || y >= b {
                continue;
            }
            let pressed = self.pressed == Some(Hit::Game(i));
            fp::studio::tile(cv, x, y, w, h, if pressed { fp::studio::PRESSED } else { fp::studio::TILE });
            fp::picture(cv, &game.id, frames.get(i).copied().unwrap_or(0), x + 20.0, y + (h - ROW_PIC) / 2.0, ROW_PIC, (fp::Hold::Centre, fp::Hold::Centre), studio::INK, None);
            let on = self.on_home.contains(&game.id);
            let (cx, cy, _, _) = self.cap_frame(i, at);
            let room = cx - ROW_GAP - ROW_WORDS;
            parts::one_line(cv, f, body, &game.name, ROW_WORDS, y + 23.0, room, studio::INK);
            parts::one_line(cv, f, body, about(&game.id), ROW_WORDS, y + 43.0, room, SOFT_ON_TILE);
            // the capsule: Play on grey; held, Add to Home on grey or On Home in black
            let key = self.editing && self.pressed == Some(Hit::Key(i));
            studio::pill(cv, f, x + w - studio::PILL_END, cy, cap_word(self.editing, on), self.editing && on, key);
        }
        cv.set_shift_y(shift);
        cv.set_clip(clip);
    }

    /// (Studio) The page's edges, once over whatever is drawn under them (faceplate 3b48da0
    /// interactions.scrollEdge): the ground over the last of what runs on under the key at the
    /// foot, and under the status band once the page is scrolled, each only while something is
    /// under it.
    fn studio_edges(&self, cv: &mut Canvas) {
        let (head, foot) = fp::studio::edges(fp::snap(self.scroll.offset()), self.reach());
        fp::studio::head_edge(cv, 0.0, fp::studio::HEAD_EDGE, head);
        fp::studio::foot_edge(cv, deck().0, foot);
    }

    /// What stands over the tiles: the key at the foot, a notice (when `notice`), the mark at the foot.
    fn draw_over(&self, cv: &mut Canvas, notice: bool) {
        let (y, h) = deck();
        let pressed = self.pressed == Some(Hit::Foot);
        // down and back on the spring `press` (one key at the foot, whichever word it has)
        let travel = self.presses.travel(0, pressed);
        if studio_on() {
            // Studio's dark key: Make a game with its plus; Done while the tiles are held
            if self.editing {
                cv.round_rect(fp::studio::rect(layout::MARGIN, y, FULL, h), fp::studio::KEY_RADIUS * fp::SCALE, fp::studio::pressed_fill(fp::studio::KEY, fp::studio::KEY_PRESSED, self.presses.tone(1, pressed)));
                let style = fp::Style { size: 15.0, line: 20.0, tracking_em: -0.022, ..fp::studio::text_style() };
                self.f.label_mid(cv, style, "Done", layout::MARGIN, layout::MARGIN + FULL, y + (h - 20.0) / 2.0, fp::studio::ON_KEY);
            } else {
                self.make_key(cv, pressed);
            }
        } else if self.editing {
            // Done: the strong key, its word set as a large key sets it; pressed, the word
            // shrinks with the plate round its middle (parts::key)
            parts::key_moving(cv, &self.f, layout::MARGIN, y, FULL, h, "", None, Tone::Strong, pressed, travel);
            let k = (h - 2.0 * travel) / h;
            let base = look().key_text();
            let style = fp::Style { tracking_em: fp::t().title.tracking_em, size: base.size * k, line: base.line * k, ..base };
            let ink = parts::key_tones(Tone::Strong, pressed).1;
            self.f.label_mid(cv, style, "Done", layout::MARGIN, layout::MARGIN + FULL, y + (h - style.line) / 2.0, ink);
        } else {
            // Make a game: the accent, as everything that leads to the agent
            parts::large_key_moving(cv, &self.f, (layout::MARGIN, y, FULL, h), "Make a game", "plus", Tone::Accent, pressed, travel);
        }
        if notice {
            self.draw_notice(cv);
        }
        fp::home_indicator(cv);
    }

    /// (Studio) Make a game: black, the agent's ring at the left of its word (fp::studio::key, as
    /// Settings' Add a setting), turning on the time since the Arcade started.
    fn make_key(&self, cv: &mut Canvas, pressed: bool) {
        let (y, h) = deck();
        let t = self.ring_t();
        // (9 Dec, item 38) its pressed black at once, fading back once let go (`Presses::tone`)
        fp::studio::key(cv, &self.f, layout::MARGIN, y, FULL, h, MAKE_WORD, true, self.presses.tone(1, pressed), RING, |cv, x, top, side, ink| {
            fp::ring::draw(cv, x + side / 2.0, top + side / 2.0, side, fp::ring::Mode::Hand, t, ink);
        });
    }

    /// The ring's time: still with motion reduced.
    fn ring_t(&self) -> f64 {
        if reduced() {
            0.0
        } else {
            self.began.elapsed().as_secs_f64()
        }
    }

    /// (Studio) Where Make a game's ring turns (device px), while it is shown and turns: the box
    /// the ring is cut to (fp::studio::key puts it 10 left of the word, the two centred), wholly
    /// inside the key's flat black, so the key drawn again in it alone is the key exactly.
    fn ring_box(&self) -> Option<Rect> {
        if !studio_on() || self.editing || reduced() {
            return None;
        }
        let (y, h) = deck();
        let style = fp::Style { size: 15.0, line: 20.0, ..fp::studio::text_style() };
        let tw = self.f.width(style, MAKE_WORD);
        let left = (layout::MARGIN + (FULL - tw - RING - 10.0) / 2.0).round();
        Some(fp::bounds(left, y + (h - RING) / 2.0, RING, RING))
    }

    /// (Studio) The ring's next turn: the key drawn again in the ring's box only.
    fn draw_ring(&self, cv: &mut Canvas) -> Option<Rect> {
        let r = self.ring_box()?.intersect(cv.bounds());
        let clip = cv.clip();
        cv.set_clip(r);
        self.make_key(cv, self.pressed == Some(Hit::Foot));
        cv.set_clip(clip);
        Some(r)
    }

    fn draw_notice(&self, cv: &mut Canvas) {
        if let Some(n) = &self.notice {
            parts::notice(cv, &self.f, &n.heading, n.message, None, false, n.top());
        }
    }

    /// Draw the screen; returns the films' frames it shows.
    fn draw(&mut self, cv: &mut Canvas) -> Vec<usize> {
        let frames = self.frames();
        if self.editing && !reduced() {
            // (the tremble at the frame's own instant, on the panel's grid: diag-perf M1)
            let t_ms = violet::frame::time().saturating_duration_since(self.edit_began).as_secs_f64() * 1000.0;
            self.draw_held(cv, &frames, |i| turn(i, t_ms));
        } else {
            self.stale = true;
            self.flat = None;
            self.draw_tiles(cv, &frames);
            if studio_on() {
                self.studio_edges(cv);
            }
            self.draw_over(cv, true);
        }
        frames
    }

    /// Edit mode's frame: the still picture, every row (tile) turned by `angle` of its index.
    fn draw_held(&mut self, cv: &mut Canvas, frames: &[usize], angle: impl Fn(usize) -> f64) {
        let studio = studio_on();
        {
            // edit mode: the screen drawn once still (what stands over the tiles too), every
            // tile turned on its middle each frame. (The canvas is the screen's own surface:
            // only the tiles' window is drawn again each frame, so nothing over or under it is
            // ever seen half drawn.)
            // (one buffer for the whole of edit mode: a scroll or a touch draws it again, it is
            // not made anew each frame)
            let mut flat = match self.flat.take() {
                Some(flat) if flat.w == cv.w && flat.h == cv.h => flat,
                _ => {
                    self.stale = true;
                    Canvas::new(cv.w, cv.h)
                }
            };
            if self.stale {
                // (9 Dec, the owner: "the Arcade still glitches") in Studio the still picture has
                // no edges and no notice: they were turned with the rows (a notice over a row
                // trembled with it) and the foot's soft edge went over itself a second time each
                // frame. They are laid over the turned picture, once, below
                self.draw_tiles(&mut flat, frames);
                if !studio {
                    self.draw_over(&mut flat, true);
                }
                cv.px.copy_from_slice(&flat.px);
                self.stale = false;
            }
            // (Studio: the rows run on under the key at the foot, so they turn there too; the key
            // is laid over them after, below)
            let (a, b) = if studio { (window().0, H) } else { window() };
            let area = fp::bounds(0.0, a, parts::W, b - a).intersect(cv.bounds());
            let at = fp::snap(self.scroll.offset());
            let n = self.games.len();
            let rects: Vec<Rect> = (0..n)
                .map(|i| {
                    let (x, y, w, h) = if studio { row_frame(n, i, at) } else { tile_frame(i, at) };
                    fp::bounds(x, y, w, h)
                })
                .collect();
            // what a turn uncovers is the ground the rows stand on: Studio's white page
            let ground = if studio { fp::studio::GROUND } else { look().ground.chassis };
            tremble::compose_with(cv, &flat, &rects, area, ground, angle);
            self.flat = Some(flat);
            if studio {
                let clip = cv.clip();
                cv.set_clip(clip.intersect(area));
                self.studio_edges(cv);
                cv.set_clip(clip);
                self.draw_over(cv, true);
            } else {
                // (the window's corners stay round over the turning tiles)
                parts::round_window(cv, layout::MARGIN, a, FULL, b - a);
            }
        }
    }
}

/// The rows of `r` where `from` differs from `c`, put into `c` (home/src/land.rs `settle`): the
/// rectangle of full rows from the first changed to the last, or None when nothing changed.
fn settle(c: &mut Canvas, from: &Canvas, r: Rect) -> Option<Rect> {
    let r = r.intersect(c.bounds()).intersect(from.bounds());
    let mut rows: Option<(i32, i32)> = None;
    for y in r.y0..r.y1 {
        let at = y as usize * c.w;
        let (a, b) = (at + r.x0 as usize, at + r.x1 as usize);
        if c.px[a..b] != from.px[a..b] {
            c.px[a..b].copy_from_slice(&from.px[a..b]);
            rows = Some(rows.map_or((y, y + 1), |(y0, _)| (y0, y + 1)));
        }
    }
    rows.map(|(y0, y1)| Rect::new(r.x0, y0, r.x1, y1))
}

fn main() {
    let mut screen = Screen::open().expect("display");
    // the surface the runtime reads (the opening movement samples it at any moment) and the
    // canvas the screen is drawn in apart: only finished rows ever go into the surface
    let mut surface = screen.canvas();
    let mut cv = Canvas::new(violet::W, violet::H);
    let events = violet::events().expect("input");
    let mut app = Arcade::new();
    app.read();
    let mut active = true;
    let mut dirty = true;
    // the whole screen presented (the first frame, and each time the Arcade is seen again):
    // then the surface is shown even where it holds the same pixels
    let mut whole = true;
    let mut drawn: Vec<usize> = Vec::new();
    let mut ring_due = Instant::now() + RING_EVERY;
    println!("arcade: ready");
    loop {
        if active {
            dirty |= app.hold();
            dirty |= app.advance(&drawn);
        }
        if active && dirty {
            drawn = app.draw(&mut cv);
            let all = cv.bounds();
            let changed = settle(&mut surface, &cv, all);
            if whole {
                screen.show_all(&surface);
                whole = false;
            } else if let Some(r) = changed {
                screen.show(&surface, r);
            }
            dirty = false;
            ring_due = Instant::now() + RING_EVERY;
        } else if active && Instant::now() >= ring_due {
            if let Some(r) = app.draw_ring(&mut cv) {
                if let Some(r) = settle(&mut surface, &cv, r) {
                    violet::frame::paced();
                    screen.show(&surface, r);
                }
            }
            ring_due = Instant::now() + RING_EVERY;
        }
        let ring = app.ring_box().map(|_| ring_due.saturating_duration_since(Instant::now()));
        let timeout = if !active {
            None
        } else if app.moving() {
            Some(violet::frame::due())
        } else {
            match (app.hold_due(), ring) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            }
        };
        let first = match timeout {
            Some(wait) => match events.recv_timeout(wait) {
                Ok(e) => Some(e),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None,
                Err(_) => return,
            },
            None => match events.recv() {
                Ok(e) => Some(e),
                Err(_) => return,
            },
        };
        let mut next = first;
        while let Some(e) = next {
            if e.kind == device::LIFECYCLE && e.value == device::FOCUS_LOST {
                active = false;
                app.edit(false);
                app.down = None;
                app.pressed = None;
                // (the key at the foot, held as the Arcade went behind, is at rest when it is
                // seen again)
                app.presses.clear();
            } else if e.focus_gained() {
                active = true;
                fp::refresh();
                app.read();
                app.shown = Instant::now();
                dirty = true;
                whole = true;
            } else if e.kind == device::LIFECYCLE && e.value == device::APPS_CHANGED {
                // a game fetched from the Store comes to the Arcade
                app.read();
                dirty = true;
            } else if matches!(e.kind, device::TOUCH_DOWN | device::TOUCH_MOVE | device::TOUCH_UP) && active {
                app.stamp = e.t_us;
                dirty |= app.touch(e.kind, e.x, e.y);
            }
            next = events.try_recv().ok();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use violet::faceplate::look::{settings_from, wear};

    /// The look is one for the whole process: a test that wears one holds it meanwhile (the
    /// library's own hold, which Home's tile tests taken in here hold too).
    fn hold_look() -> std::sync::MutexGuard<'static, ()> {
        violet::faceplate::look::hold_worn()
    }

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    /// handoff/screens/arcade.json: the title, then Chess across the width (12, 106, 336 × 166),
    /// Meld half as wide under it (12, 276, 166 × 166), "Make a game" (12, 707, 336 × 81).
    #[test]
    fn the_arcade_is_laid_out_as_the_reference_measures_it() {
        let _look = hold_look();
        wear(settings_from(&[]));
        assert_eq!(top(), 106.0);
        assert_eq!(deck(), (707.0, 81.0));
        assert_eq!(window(), (106.0, 703.0));
        assert_eq!(tile_frame(0, 0.0), (12.0, 106.0, 336.0, 166.0));
        assert_eq!(tile_frame(1, 0.0), (12.0, 276.0, 166.0, 166.0));
        assert_eq!(tile_frame(2, 0.0), (182.0, 276.0, 166.0, 166.0));
        assert_eq!(tile_frame(3, 0.0), (12.0, 446.0, 166.0, 166.0));
        // arcade-edit.json: the key 8 inside the tile's top right corner, 32 square
        assert_eq!(key_frame(0, 0.0), (308.0, 114.0, 32.0, 32.0));
        assert_eq!(key_frame(1, 0.0), (138.0, 284.0, 32.0, 32.0));
        // nine games are more than the window holds: it scrolls, and ends 24 under the last row
        assert_eq!(content(2), 4.0 * 85.0 - 4.0 + 24.0);
        assert_eq!(content(9), 10.0 * 85.0 - 4.0 + 24.0);
        assert!(content(9) > 703.0 - 106.0);
    }

    #[test]
    fn the_games_are_the_handsets_games_the_one_played_last_first() {
        let listing = "music\tMusic\nmeld\tMeld\narcade\tArcade\nmoonlander\tMoonlander\nchess\tChess\nstore\tStore\nhypernova\tHypernova\n";
        let names = |recent: &[String]| games_of(listing, recent).into_iter().map(|g| g.name).collect::<Vec<_>>();
        assert_eq!(names(&[]), ["Chess", "Meld", "Moon Lander", "Hypernova"]);
        let recent = played(&played(&[], "chess"), "moonlander");
        assert_eq!(recent, ids(&["moonlander", "chess"]));
        assert_eq!(names(&recent), ["Moon Lander", "Chess", "Meld", "Hypernova"]);
        // played again it comes first again, and only once
        assert_eq!(played(&recent, "chess"), ids(&["chess", "moonlander"]));
        let many = (0..20).fold(Vec::new(), |r, i| played(&r, &format!("g{i}")));
        assert_eq!(many.len(), RECENT_MAX);
    }

    #[test]
    fn held_the_tiles_carry_their_key_and_a_touch_on_it_is_the_key_not_the_tile() {
        let _look = hold_look();
        wear(settings_from(&[]));
        let mut arcade = Arcade::new();
        arcade.games = games_of("chess\tChess\nmeld\tMeld\n", &[]);
        assert_eq!(arcade.hit(320.0, 130.0), Some(Hit::Game(0)), "at rest no key");
        assert_eq!(arcade.hit(180.0, 747.0), Some(Hit::Foot));
        assert_eq!(arcade.hit(100.0, 350.0), Some(Hit::Game(1)));
        assert_eq!(arcade.hit(260.0, 350.0), None, "beside the tiles");
        arcade.edit(true);
        assert_eq!(arcade.hit(320.0, 130.0), Some(Hit::Key(0)));
        // its touch reaches 8 further
        assert_eq!(arcade.hit(302.0, 110.0), Some(Hit::Key(0)));
        assert_eq!(arcade.hit(154.0, 300.0), Some(Hit::Key(1)));
        assert_eq!(arcade.hit(60.0, 200.0), Some(Hit::Game(0)));
    }

    /// The key at the foot goes down on the spring `press` (not 2 px in one frame) and comes
    /// back on it: frames run while it moves (in edit mode the still screen under the tiles is
    /// drawn again for it), none once it rests (the films of the tiles played out).
    #[test]
    fn the_key_at_the_foot_goes_down_and_back_on_the_press_spring_and_then_rests() {
        let _look = hold_look();
        wear(settings_from(&[]));
        let mut arcade = Arcade::new();
        arcade.games = games_of("chess\tChess\nmeld\tMeld\n", &[]);
        arcade.shown -= Duration::from_secs(5);
        let mut cv = Canvas::new(violet::W, violet::H);
        let drawn = arcade.draw(&mut cv);
        assert!(!arcade.moving() && !arcade.advance(&drawn), "nothing moves before the touch");
        arcade.edit(true);
        let drawn = arcade.draw(&mut cv);
        let (y, h) = deck();
        let (x, y) = (fp::px(180.0), fp::px(y + h / 2.0));
        arcade.touch(device::TOUCH_DOWN, x, y);
        assert_eq!(arcade.pressed, Some(Hit::Foot));
        arcade.draw(&mut cv);
        assert!(!arcade.stale);
        assert!(arcade.advance(&drawn) && arcade.stale, "Done goes down: the still screen is drawn again");
        std::thread::sleep(Duration::from_millis(30));
        let part = arcade.presses.travel(0, true);
        assert!(part > 0.0 && part < fp::tokens::press::TRAVEL, "part of the way down: {part}");
        // Done: edit mode ends, and the key comes back on its spring as Make a game
        arcade.touch(device::TOUCH_UP, x, y);
        assert!(!arcade.editing && arcade.pressed.is_none());
        let drawn = arcade.draw(&mut cv);
        assert!(arcade.moving() && arcade.advance(&drawn), "frames while it comes back");
        std::thread::sleep(Duration::from_millis(400));
        assert!(!arcade.moving() && !arcade.advance(&drawn), "at rest it asks for no frames");
        assert_eq!(arcade.presses.travel(0, false), 0.0);
    }

    /// A drag that begins on the key at the foot slides off the key and moves nothing: the
    /// list never learnt where that finger came down, so it would move from where the last
    /// drag on it came down (180 px and more past its end, and back on the spring). A drag
    /// in the window moves the list as before.
    #[test]
    fn a_drag_that_begins_on_the_key_at_the_foot_never_moves_the_list() {
        let _look = hold_look();
        wear(settings_from(&[]));
        let mut arcade = Arcade::new();
        arcade.games = (0..9).map(|i| Game { id: format!("g{i}"), name: format!("Game {i}") }).collect();
        arcade.shown -= Duration::from_secs(10);
        let (a, b) = window();
        assert!(arcade.reach() > 0.0, "nine games scroll");
        // a drag in the window: the list follows it (and is stopped where it is let go)
        let (x, from) = (fp::px(180.0), 600.0);
        arcade.touch(device::TOUCH_DOWN, x, fp::px(from));
        for step in 1..=10 {
            arcade.touch(device::TOUCH_MOVE, x, fp::px(from - 20.0 * step as f32));
        }
        let scrolled = arcade.scroll.offset();
        assert!(scrolled > 100.0 && scrolled <= arcade.reach(), "the list follows the finger: {scrolled}");
        arcade.touch(device::TOUCH_UP, x, fp::px(from - 200.0));
        arcade.scroll.set(scrolled);
        // a drag from the key at the foot up into the window
        let (dy, dh) = deck();
        let foot = dy + dh / 2.0;
        assert!(foot >= b && from >= a);
        arcade.touch(device::TOUCH_DOWN, x, fp::px(foot));
        assert_eq!(arcade.pressed, Some(Hit::Foot));
        let mut changed = false;
        for step in 1..=15 {
            if arcade.pressed.is_none() {
                // (slid off the key: the moves after it change nothing on the screen)
                arcade.stale = false;
            }
            changed |= arcade.touch(device::TOUCH_MOVE, x, fp::px(foot - 10.0 * step as f32));
            assert_eq!(arcade.scroll.offset(), scrolled, "the list stays where it is");
        }
        assert!(changed, "the key it slid off is drawn again");
        assert!(!arcade.stale, "and nothing is drawn again for the moves that change nothing");
        assert_eq!(arcade.pressed, None, "it pressed nothing");
        arcade.touch(device::TOUCH_UP, x, fp::px(foot - 150.0));
        assert!(!arcade.scroll.moving() && arcade.scroll.offset() == scrolled, "and nothing springs back");
        // a list running on when that finger came down runs on
        arcade.stamp = 50_000_000;
        arcade.touch(device::TOUCH_DOWN, x, fp::px(from));
        for step in 1..=6 {
            arcade.stamp += 8_000;
            arcade.touch(device::TOUCH_MOVE, x, fp::px(from + 15.0 * step as f32));
        }
        arcade.stamp += 8_000;
        arcade.touch(device::TOUCH_UP, x, fp::px(from + 90.0));
        assert!(arcade.scroll.moving(), "thrown");
        arcade.touch(device::TOUCH_DOWN, x, fp::px(foot));
        arcade.touch(device::TOUCH_MOVE, x, fp::px(foot - 40.0));
        arcade.touch(device::TOUCH_UP, x, fp::px(foot - 40.0));
        assert!(arcade.scroll.moving(), "not caught by a finger off the window");
    }

    #[test]
    fn a_long_hold_on_a_game_begins_edit_mode_and_a_touch_beside_the_tiles_ends_it() {
        let _look = hold_look();
        wear(settings_from(&[]));
        let mut arcade = Arcade::new();
        arcade.games = games_of("chess\tChess\nmeld\tMeld\n", &[]);
        let (x, y) = (fp::px(100.0), fp::px(350.0));
        fp::feel::record(true);
        arcade.touch(device::TOUCH_DOWN, x, y);
        assert_eq!(arcade.pressed, Some(Hit::Game(1)));
        assert!(arcade.hold_due().is_some_and(|d| d > Duration::ZERO));
        assert!(!arcade.hold(), "not yet");
        arcade.down.as_mut().unwrap().at -= Duration::from_millis(gesture::LONG_PRESS as u64);
        assert!(arcade.hold());
        assert!(arcade.editing);
        // the lift of the finger that held opens nothing
        arcade.touch(device::TOUCH_UP, x, y);
        assert_eq!(fp::feel::take(), ["commit"], "edit mode begins with a commit");
        assert!(arcade.editing && arcade.pressed.is_none());
        // a touch on a tile in edit mode does nothing; beside the tiles it ends edit mode
        arcade.touch(device::TOUCH_DOWN, x, y);
        arcade.touch(device::TOUCH_UP, x, y);
        assert!(arcade.editing);
        arcade.touch(device::TOUCH_DOWN, fp::px(260.0), fp::px(350.0));
        arcade.touch(device::TOUCH_UP, fp::px(260.0), fp::px(350.0));
        assert!(!arcade.editing);
        assert_eq!(fp::feel::take(), ["tick"], "and ends with a tick");
        fp::feel::record(false);
    }

    /// os/apps/arcade.js: the tiles tremble as Home's, every second one (`nth-child(even)`, the
    /// second, fourth ... game) `alternate-reverse` over 0.16 s.
    #[test]
    fn every_second_tile_trembles_the_other_way_first_and_slower() {
        // (the turn reads the look: Studio's rows all turn one way, and motion reduced none. Read
        // unheld it raced the tests that wear one: the first read of the process put the stored
        // look in place under a test that had just worn Studio, 1 run in 5)
        let _look = hold_look();
        wear(settings_from(&[]));
        assert_eq!(turn(0, 50.0), tremble::angle(0, 50.0));
        assert_eq!(turn(2, 50.0), tremble::angle(2, 50.0));
        let deg = |i, t: f64| turn(i, t).to_degrees();
        // (each tile is 37 ms ahead of the one before: the second starts its first way at −37 ms)
        assert!((deg(1, -37.0) - 0.7).abs() < 1e-6, "from 0.7°");
        assert!((deg(1, 160.0 - 37.0) + 0.7).abs() < 1e-6, "to −0.7° in 0.16 s");
        assert!((deg(3, 320.0 - 3.0 * 37.0) - 0.7).abs() < 1e-6);
    }

    /// Edit mode draws its still screen into one buffer and turns the tiles from it: a frame
    /// that has to draw it again (a scroll, a touch) does not make a new one.
    #[test]
    fn edit_mode_keeps_one_still_buffer_and_lets_it_go_when_it_ends() {
        let _look = hold_look();
        wear(settings_from(&[]));
        let mut arcade = Arcade::new();
        arcade.games = games_of("chess\tChess\nmeld\tMeld\n", &[]);
        let mut cv = Canvas::new(violet::W, violet::H);
        arcade.edit(true);
        arcade.draw(&mut cv);
        let first = arcade.flat.as_ref().map(|f| f.px.as_ptr()).expect("the still screen");
        assert!(!arcade.stale);
        arcade.touch(device::TOUCH_DOWN, fp::px(100.0), fp::px(350.0));
        assert!(arcade.stale);
        arcade.draw(&mut cv);
        assert_eq!(arcade.flat.as_ref().map(|f| f.px.as_ptr()), Some(first), "the same buffer, drawn again");
        arcade.edit(false);
        assert!(arcade.flat.is_none());
    }

    /// The key at the foot is the accent ("Make a game") and, held, the strong "Done"; held,
    /// each tile carries its key on the ground's tone, and a game on Home has it strong.
    #[test]
    fn the_foot_is_the_accent_at_rest_and_done_while_held() {
        let _look = hold_look();
        wear(settings_from(&[]));
        let mut arcade = Arcade::new();
        arcade.games = games_of("chess\tChess\nmeld\tMeld\n", &[]);
        arcade.shown -= Duration::from_secs(10);
        let mut cv = Canvas::new(violet::W, violet::H);
        let at = |cv: &Canvas, x: f32, y: f32| cv.get(fp::px(x), fp::px(y)) | 0xff00_0000;
        arcade.draw(&mut cv);
        // (the accent key is the shared key's: lit from its corner and grained, as the look has it)
        let foot = at(&cv, 180.0, 720.0);
        let (r, b) = (foot >> 16 & 0xff, foot & 0xff);
        assert!(r > 0xc0 && b < 0x60, "the accent: {foot:08x}");
        assert_eq!(at(&cv, 330.0, 120.0), look().boxes.key | 0xff00_0000, "no key at rest");
        arcade.edit(true);
        arcade.on_home = vec!["meld".into()];
        for _ in 0..2 {
            arcade.draw(&mut cv);
            assert_eq!(at(&cv, 30.0, 720.0), look().ground.strong | 0xff00_0000);
        }
        // (the keys' corners, which the tremble barely moves)
        assert_eq!(at(&cv, 324.0, 117.0), look().ground.chassis | 0xff00_0000);
        assert_eq!(at(&cv, 154.0, 287.0), look().ground.strong | 0xff00_0000);
    }

    /// A notice comes out of the island on the opening glide and goes back on the closing one,
    /// never past its place.
    #[test]
    fn the_notice_comes_and_goes_on_the_glide() {
        let _look = hold_look();
        use violet::faceplate::spring::{GLIDE_CLOSE, GLIDE_OPEN};
        wear(settings_from(&[]));
        let mut arcade = Arcade::new();
        let now = Instant::now();
        let mut drop = Glide::at(0.0);
        drop.to(1.0, true, 0.0, now);
        let n = Notice { heading: "Chess".into(), message: "is on Home as well", until: now + NOTICE, drop, leaving: false };
        assert_eq!(n.top(), -parts::NOTICE_HIGH, "above the screen at first");
        // from rest: under a tenth of the way at the first frame, nine tenths after one response
        let mut d = n.drop;
        assert!(d.advance(now + Duration::from_millis(16)) < 0.1);
        assert!(d.advance(now + Duration::from_secs_f32(GLIDE_OPEN)) >= 0.9);
        let mut most: f32 = 0.0;
        let mut last: f32 = 0.0;
        for ms in (0..1000).step_by(8) {
            let v = d.advance(now + Duration::from_millis(ms));
            assert!(v >= last, "{v} after {last}");
            most = most.max(v);
            last = v;
        }
        assert!(most <= 1.0 && !d.moving());
        arcade.notice = Some(Notice { drop: d, ..n });
        assert_eq!(arcade.notice.as_ref().unwrap().top(), parts::NOTICE_TOP);
        // its time up, it leaves closing, from where it stands, and is gone once it is back in
        // the island
        // (as of the frame being drawn: violet::frame::time() is on the panel's grid, and may
        // stand up to a period before the clock this test read when it began)
        arcade.notice.as_mut().unwrap().until = violet::frame::time();
        assert!(arcade.advance(&[]));
        let t1 = Instant::now();
        let n = arcade.notice.as_ref().unwrap();
        assert!(n.leaving && n.drop.target == 0.0 && n.drop.moving() && n.drop.value == 1.0);
        let mut d = n.drop;
        assert!(d.advance(t1 + Duration::from_secs_f32(GLIDE_CLOSE)) <= 0.1);
        assert!(d.advance(t1 + Duration::from_secs_f32(2.0 * GLIDE_CLOSE)) == 0.0 && !d.moving());
        arcade.notice.as_mut().unwrap().drop.set(0.0);
        arcade.advance(&[]);
        assert!(arcade.notice.is_none());
    }

    fn studio_arcade() -> Arcade {
        wear(settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio"), ("seam", "4")]));
        let mut arcade = Arcade::new();
        arcade.games = games_of("chess\tChess\nmeld\tMeld\n", &[]);
        arcade.shown -= Duration::from_secs(10);
        arcade
    }

    /// (9 Dec, faceplate 04ab946) owner-arcade.json: the card of the game played last at
    /// (12, 276) 336 × 172, its Play 76 × 44 at (252, 384); All games at 472; the rows 86 high
    /// from 504, 4 apart, their Play capsule 58 × 36 16 from the row's end (274, 529); Make a game
    /// 63 high, 12 over the foot (725), what scrolls ending 4 over it. owner-arcade-held: the
    /// capsule says Add to Home (113.52 wide at 218.48).
    #[test]
    fn studio_s_arcade_stands_where_owner_arcade_measures_it() {
        let _look = hold_look();
        let mut arcade = studio_arcade();
        assert_eq!(deck(), (725.0, 63.0));
        assert_eq!(window(), (0.0, 721.0));
        assert_eq!(last_frame(0.0), (12.0, 276.0, 336.0, 172.0));
        assert_eq!(group_top(2), 472.0);
        assert_eq!(row_frame(2, 0, 0.0), (12.0, 504.0, 336.0, 86.0));
        assert_eq!(row_frame(2, 1, 0.0), (12.0, 594.0, 336.0, 86.0));
        assert_eq!(arcade.cap_frame(0, 0.0), (274.0, 529.0, 58.0, 36.0));
        arcade.edit(true);
        let (x, y, w, h) = arcade.cap_frame(1, 0.0);
        assert!((x - 218.48).abs() < 1.5 && (w - 113.52).abs() < 1.5 && (y, h) == (619.0, 36.0), "Add to Home: {x} {w}");
        arcade.edit(false);
        // two games scroll by what their page's end (24, 24 and the window's 32) leaves over the
        // foot (the design: 38 of a window 1 lower); nine scroll, and end 80 under the last row
        assert_eq!(arcade.reach(), 680.0 + 80.0 - 721.0);
        arcade.games = (0..9).map(|i| Game { id: format!("g{i}"), name: format!("Game {i}") }).collect();
        assert_eq!(studio_content(9), 504.0 + 9.0 * 90.0 - 4.0 + 80.0);
        assert_eq!(arcade.reach(), studio_content(9) - 721.0);
    }

    /// (9 Dec, the owner: "if you open the Arcade ... the Make a game button glitches and flashes,
    /// and some of the stuff on screen also flashes") In Studio the pictures stand at rest from the
    /// first frame (the design's bare fp-dots), so nothing is drawn again while the Arcade opens:
    /// the frame drawn as it starts is the frame a second later but for the ring in Make a game,
    /// which turns in its own box, inside the key.
    #[test]
    fn studio_s_first_frame_is_its_final_frame() {
        let _look = hold_look();
        let mut arcade = studio_arcade();
        arcade.shown = Instant::now();
        arcade.began = Instant::now();
        assert!(arcade.frames().iter().all(|&f| f == 0), "the pictures at rest as it opens");
        assert!(!arcade.moving(), "nothing plays: no frame is asked for");
        let mut first = Canvas::new(violet::W, violet::H);
        arcade.draw(&mut first);
        for ms in [100u64, 400, 900, 1600, 3200] {
            arcade.shown = Instant::now() - Duration::from_millis(ms);
            arcade.began = Instant::now() - Duration::from_millis(ms);
            assert!(arcade.frames().iter().all(|&f| f == 0));
            assert!(!arcade.advance(&[0, 0]), "{ms} ms in nothing has changed");
            let mut later = Canvas::new(violet::W, violet::H);
            arcade.draw(&mut later);
            let ring = arcade.ring_box().expect("the ring turns");
            let mut changed = 0;
            for y in 0..violet::H {
                for x in 0..violet::W {
                    let i = y * violet::W + x;
                    if first.px[i] != later.px[i] {
                        assert!(ring.contains(x as i32, y as i32), "{ms} ms: ({x}, {y}) changed outside the ring");
                        changed += 1;
                    }
                }
            }
            assert!(changed > 0 || ms == 0, "the ring turns");
            // the ring's own turn, drawn in its box alone, is the whole frame drawn at that time
            let mut turned = Canvas::new(violet::W, violet::H);
            turned.px.copy_from_slice(&first.px);
            let r = arcade.draw_ring(&mut turned).unwrap();
            assert_eq!(r, ring);
            // (the ring's time runs on between the two: they agree but for a grain's faint edge)
            let mut most = 0u32;
            for i in 0..turned.px.len() {
                let (a, b) = (turned.px[i], later.px[i]);
                for k in [0, 8, 16] {
                    most = most.max(((a >> k) & 0xff).abs_diff((b >> k) & 0xff));
                }
            }
            assert!(most <= 48, "{ms} ms: the ring drawn alone is the frame (most {most})");
        }
        // with motion reduced the ring stands still and nothing is drawn again
        wear(settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio"), ("seam", "4"), ("reduce", "on")]));
        assert_eq!(arcade.ring_box(), None);
    }

    /// owner-arcade.json (faceplate 3c69650): Make a game, its ring 28 at (114.31, 742.5), the
    /// word 10 to its right; held, Done has no ring.
    #[test]
    fn studio_s_make_a_game_carries_the_agents_ring_where_the_design_has_it() {
        let _look = hold_look();
        let mut arcade = studio_arcade();
        let r = arcade.ring_box().unwrap();
        assert_eq!((r.y0, r.y1), (fp::px(742.5), fp::px(770.5)));
        assert!((r.x0 as f32 / fp::SCALE - 114.31).abs() <= 1.0, "the ring at {}", r.x0 as f32 / fp::SCALE);
        assert_eq!(r.width(), fp::px(28.0));
        let mut cv = Canvas::new(violet::W, violet::H);
        arcade.draw(&mut cv);
        // the ring is light on the black key: some of its grains in the box are lit
        let lit = (r.y0..r.y1).flat_map(|y| (r.x0..r.x1).map(move |x| (x, y))).filter(|&(x, y)| cv.px[y as usize * violet::W + x as usize] & 0xff > 0x40).count();
        assert!(lit > 20, "the ring's grains: {lit}");
        arcade.edit(true);
        assert_eq!(arcade.ring_box(), None, "Done has no ring");
    }

    /// The surface is only ever given finished rows: `settle` writes the rows that changed and
    /// says where; with nothing changed, nothing is written.
    #[test]
    fn the_surface_takes_only_finished_rows_where_they_changed() {
        let (w, h) = (8, 6);
        let mut surface = Canvas::new(w, h);
        let mut apart = Canvas::new(w, h);
        let all = Rect::new(0, 0, w as i32, h as i32);
        assert_eq!(settle(&mut surface, &apart, all), None);
        apart.px[2 * w + 3] = 0xffff_ffff;
        apart.px[4 * w + 1] = 0xffff_ffff;
        assert_eq!(settle(&mut surface, &apart, all), Some(Rect::new(0, 2, w as i32, 5)));
        assert!(surface.px[..] == apart.px[..]);
        assert_eq!(settle(&mut surface, &apart, all), None);
    }

    /// A touch on the card plays the game played last, on a row that game; held, a row's capsule
    /// is its key, and a touch on a row or the card (anything but a capsule or Done) ends it.
    #[test]
    fn studio_s_arcade_answers_where_it_is_touched() {
        let _look = hold_look();
        let mut arcade = studio_arcade();
        assert_eq!(arcade.hit(180.0, 360.0), Some(Hit::Last));
        assert_eq!(arcade.hit(180.0, 547.0), Some(Hit::Game(0)));
        assert_eq!(arcade.hit(300.0, 637.0), Some(Hit::Game(1)), "the capsule at rest is the row's");
        assert_eq!(arcade.hit(180.0, 470.0), None, "All games");
        assert_eq!(arcade.hit(180.0, 747.0), Some(Hit::Foot));
        // held: a long hold on a row (not the card)
        let (x, y) = (fp::px(180.0), fp::px(547.0));
        arcade.touch(device::TOUCH_DOWN, x, y);
        arcade.down.as_mut().unwrap().at -= Duration::from_millis(gesture::LONG_PRESS as u64);
        assert!(arcade.hold() && arcade.editing);
        arcade.touch(device::TOUCH_UP, x, y);
        assert!(arcade.editing, "the lift of the hold ends nothing");
        assert_eq!(arcade.hit(300.0, 637.0), Some(Hit::Key(1)));
        assert_eq!(arcade.hit(215.0, 547.0), Some(Hit::Key(0)), "its touch reaches 8 further");
        arcade.touch(device::TOUCH_DOWN, fp::px(100.0), fp::px(637.0));
        arcade.touch(device::TOUCH_UP, fp::px(100.0), fp::px(637.0));
        assert!(!arcade.editing, "a touch on a row ends it");
        // the card is not held
        arcade.touch(device::TOUCH_DOWN, fp::px(180.0), fp::px(360.0));
        assert_eq!(arcade.hold_due(), None);
        arcade.touch(device::TOUCH_UP, fp::px(180.0), fp::px(360.0));
    }

    /// (9 Dec, the owner: "the Arcade still glitches") Held, the rows are turned from the still
    /// page and the page's edges and the notice are laid over the turned picture once: a frame
    /// with every row at rest is the held page drawn still, pixel for pixel (before, the foot's
    /// soft edge went over itself and a notice turned with the rows under it).
    #[test]
    fn studio_s_held_frame_at_rest_is_the_still_page() {
        let _look = hold_look();
        let mut arcade = studio_arcade();
        arcade.games = (0..9).map(|i| Game { id: if i == 0 { "chess".into() } else { format!("g{i}") }, name: format!("Game {i}") }).collect();
        let (a, b) = window();
        arcade.scroll.resize(b - a, arcade.reach());
        arcade.scroll.set(120.0);
        arcade.edit(true);
        let now = Instant::now();
        let mut drop = Glide::at(1.0);
        drop.set(1.0);
        arcade.notice = Some(Notice { heading: "Game 3".into(), message: "is on Home as well", until: now + NOTICE, drop, leaving: false });
        let frames = arcade.frames();
        let mut held = Canvas::new(violet::W, violet::H);
        arcade.stale = true;
        arcade.draw_held(&mut held, &frames, |_| 0.0);
        let mut still = Canvas::new(violet::W, violet::H);
        arcade.draw_tiles(&mut still, &frames);
        arcade.studio_edges(&mut still);
        arcade.draw_over(&mut still, true);
        let differ = held.px.iter().zip(&still.px).filter(|(a, b)| (*a | 0xff00_0000) != (*b | 0xff00_0000)).count();
        assert_eq!(differ, 0, "{differ} pixels differ");
        // and turned, only the rows' rooms change: the head and the foot's key stand still
        let mut turned = Canvas::new(violet::W, violet::H);
        arcade.stale = true;
        arcade.draw_held(&mut turned, &frames, |_| 0.7f64.to_radians());
        let row = |y: f32| fp::px(y) as usize * violet::W;
        assert_eq!(turned.px[row(60.0)..row(100.0)], still.px[row(60.0)..row(100.0)], "the head");
        // (9 Dec, evening: the rows run on under the key at the foot and turn there too, so what
        // its round corners let through moves; the key itself, inside its corners, stands still)
        let (x0, x1) = (fp::px(layout::MARGIN + fp::studio::KEY_RADIUS) as usize, fp::px(layout::MARGIN + FULL - fp::studio::KEY_RADIUS) as usize);
        for y in fp::px(730.0) as usize..fp::px(780.0) as usize {
            assert_eq!(turned.px[y * violet::W + x0..y * violet::W + x1], still.px[y * violet::W + x0..y * violet::W + x1], "the key at the foot, row {y}");
        }
    }

    /// Motion reduced: held, the rows stand still (`prefers-reduced-motion`): no frame is asked
    /// for, and the page is drawn as it stands.
    #[test]
    fn studio_s_rows_stand_still_with_motion_reduced() {
        let _look = hold_look();
        wear(settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio"), ("reduce", "on")]));
        let mut arcade = Arcade::new();
        arcade.games = games_of("chess\tChess\nmeld\tMeld\n", &[]);
        arcade.shown -= Duration::from_secs(10);
        arcade.edit(true);
        let mut cv = Canvas::new(violet::W, violet::H);
        let drawn = arcade.draw(&mut cv);
        assert!(!arcade.moving() && !arcade.advance(&drawn), "nothing moves");
        assert!(arcade.flat.is_none());
        assert_eq!(turn(1, 50.0), 0.0);
    }

    #[test]
    fn store_installed_games_appear_in_arcade_and_render_cleanly() {
        let _look = hold_look();
        wear(settings_from(&[]));
        let listing = "music\tMusic\nkino\tKino\nhypernova\tHypernova\nbastion\tBastion\nstack\tStack\norbit\tOrbit\nmeld\tMeld\nmoonlander\tMoon Lander\nskybreak\tSkybreak\nvioletcity\tViolet City\n";
        let mut arcade = Arcade::new();
        arcade.games = games_of(listing, &[]);
        let ids: Vec<&str> = arcade.games.iter().map(|g| g.id.as_str()).collect();
        assert_eq!(ids, ["meld", "moonlander", "hypernova", "orbit", "stack", "bastion", "skybreak", "violetcity"]);
        arcade.shown -= Duration::from_secs(10);
        let mut cv = Canvas::new(violet::W, violet::H);
        arcade.draw(&mut cv);
    }
}
