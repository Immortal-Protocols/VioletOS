//! Music in Studio (faceplate os/apps/music.js, the `.mx` root and its `.mxp` pages; 8 Dec): two
//! places at the foot in the studio's sliding container, Genres (the eighteen, two to a row, each
//! its instrument drawn by hand and boiling) and Tapes (every tape as a row, its sound's picture
//! at the right). What plays rides over the places as a tile with one black key. A genre opens to
//! its tapes and a dark key with the agent's ring; a tape to its picture, one black Play and its
//! tracks; the player is a white page: the grille, the title, a line to wind along, three round
//! keys and the volume as a key of the page. Measured on the owner-music* reference pictures.
//!
//! (9 Dec, faceplate 8157a77, the owner: "Music should also start with the Music text, then the
//! number of titles, then a row that says Favourites with all favourites, and then genres,
//! redesigned"; owner-music, -open, -end, -search, -favs, -player) The first page is the head of
//! the Recorder and the Store: Music, the number of titles as the figure, "titles · 31 tapes", the
//! field Search music (a search lists the titles found as rows); Favourites one row with a black
//! heart key that plays them (the row opens their page, as a tape's); "Genres · 18" and each genre
//! a pill of the list's size with its sketch and a chevron, opening in place to its tapes and the
//! agent's row (380 ms on the settling curve); Make a mixtape under them. The player's top right
//! has a round heart key that keeps a title.
//!
//! Everything here is drawn when the Studio design is in use; Music's own look stays as it was.
use super::{sketch, time, Drag, Hit, Music, Scene};
use crate::{library::Track, tapes, ui::PlaylistKind, ui::View};
use std::time::{Duration, Instant};
use violet::keyboard;
use violet::{
    faceplate::{
        self as fp,
        interactions::haptics::scrub_line as line,
        ring,
        spring::Motion,
        studio::{self as st, EDGE, IN, INK, KEY, KEY_H, KEY_PRESSED, KEY_RADIUS, ON_KEY, PRESSED, ROW_H, ROW_RADIUS, TILE},
        tokens::spring,
        Style, SCALE,
    },
    mix, Canvas, Color, Rect,
};

/// The places at the foot.
pub const PLACES: [&str; 2] = ["Genres", "Tapes"];
/// The row of the tape that plays (`.mx-row.is-now`).
const NOW: Color = 0xFFE4E4E4;
/// The share of the volume (`fp-slider` level layer).
const LEVEL: Color = 0xFFA6A6A6;
/// The page's name (`.mx-name`): its line's top, then 24 to what follows (`.mx-scroll` 48).
const NAME_TOP: f32 = 60.0; // (9 Dec, the owner: every first page's name at the Recorder's and Notes' height; faceplate c77c259 interactions.studioTitle)
const FIRST: f32 = NAME_TOP + 22.0 + 24.0; // (106 since the name stands at 60: owner-music-tapes, 9 Dec)
/// The tops of the pages over the root (`.mxp-top`: 44 down, a round key of 44).
const PAGE_TOP: f32 = 88.0;
/// The places: 56 high, 12 over the screen's foot (the one rule of every foot, 9 Dec); the mini
/// player 64 over them, 4 apart; both 12 from the screen's sides.
const PLACES_Y: f32 = 800.0 - st::FOOT_BOTTOM - st::PLACES_H;
const SIDE: f32 = st::FOOT_SIDE;
const MINI_H: f32 = 64.0;
/// A track's row on a tape (`min-height: 64px`).
const TRACK_H: f32 = 64.0;
/// The agent's ring in a dark key (`.mx-key os-ring`), and how often it is drawn again.
const RING: f32 = 28.0;
const RING_FPS: f32 = 30.0;
/// The tape line (`.mxp-line`): 24 in from the deck's 8; its track 22 high.
const LINE_X: f32 = 32.0;
const LINE_W: f32 = 296.0;
/// The length of the line a finger winds along.
pub const LINE_SPAN: f32 = LINE_W;

// ---- the first page (owner-music and the rest of 9 Dec): its head, Favourites, the genres
/// The head (`.mx-head`): the figure's line (64 thin) and what it counts, the field 52 high and
/// 16 under it what follows; everything 12 in, 336 wide (`.mx-list`).
const FIGURE_TOP: f32 = 130.0;
const COUNTS_TOP: f32 = 200.0;
const FIELD_TOP: f32 = 244.0;
const HEAD_END: f32 = FIELD_TOP + st::FIELD_H + 16.0;
const X: f32 = 12.0;
const W: f32 = 336.0;
/// A row of the list (`.mx-list .mx-row`): its words 20 in, 18 from its end.
const ROW_IN: f32 = 20.0;
const ROW_END: f32 = 18.0;
/// A group's name (`.mx-list .mx-group`): 20 in, its count 8 from the list's end; 20 over it
/// (none when it comes first), 8 under it.
const GROUP_IN: f32 = 20.0;
const GROUP_END: f32 = 8.0;
/// A found title's row and a favourite's (`min-height: 64px`).
const FOUND_H: f32 = 64.0;
/// A genre's pill (`.mx-pill`): its head 86 high; its sketch 56 (16 down, 52 from the pill's
/// end), its chevron 10 × 16 18 from the end; open, its rows 60 high 8 in, the last 8 over its foot.
const SKETCH: f32 = 56.0;
const SKETCH_X: f32 = X + W - ROW_END - 10.0 - 14.0 - SKETCH + 2.0;
const INNER_H: f32 = 60.0;
const INNER_IN: f32 = 8.0;
/// How long a pill takes to open or close, on the settling curve (`.mx-pill` transition 380ms
/// cubic-bezier(.16, 1, .3, 1)).
const FOLD_MS: f32 = 380.0;
/// The agent's ring in a pill's row (`.mx-make os-ring`): 22, 10 before its words.
const RING_SM: f32 = 22.0;
/// A pill's chevron and a row's hairline (black at 32 % and at 6 %, on the tile); a pressed row
/// inside a pill (`.mx-in button:active`).
const CHEVRON: Color = 0xFFA3A3A3;
const HAIRLINE: Color = 0xFFE2E2E2;
const INNER_PRESSED: Color = 0xFFE4E4E4;

/// The look of the player: where its parts stand (`.mxp`: the top, the face, the deck from the
/// foot up with gaps of 20).
struct Deck {
    face: (f32, f32),
    grille: (f32, f32, f32),
    title: f32,
    line: f32,
    keys: f32,
    volume: f32,
}

fn deck() -> Deck {
    // (9 Dec) the volume is the player's foot: 12 over the bottom, as every key at a foot
    let volume = 800.0 - st::FOOT_BOTTOM - KEY_H;
    let keys = volume - 20.0 - 84.0;
    let line = keys - 20.0 - 50.0;
    let title = line - 20.0 - 42.0;
    let face = (PAGE_TOP, title);
    // the grille: 92 % of the face's width less 24 or its height, the smaller, never under 120
    let side = ((360.0 - 24.0f32).min(face.1 - face.0) * 0.92).max(120.0);
    Deck { face, grille: ((360.0 - side) / 2.0, face.0 + (face.1 - face.0 - side) / 2.0, side), title, line, keys, volume }
}

/// The curve of the line's settling (`cubic-bezier(.16, 1, .3, 1)`): progress at share `t` of the time.
fn settle_curve(t: f32) -> f32 {
    let (x1, y1, x2, y2) = (0.16f32, 1.0f32, 0.3f32, 1.0f32);
    let bez = |a: f32, b: f32, u: f32| 3.0 * a * u * (1.0 - u) * (1.0 - u) + 3.0 * b * u * u * (1.0 - u) + u * u * u;
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if bez(x1, x2, mid) < t { lo = mid } else { hi = mid }
    }
    bez(y1, y2, (lo + hi) / 2.0)
}

/// A value carried to 0 or 1 over a fixed time on the settling curve (the line held and let go).
#[derive(Clone, Copy, Debug)]
pub struct Settle {
    from: f32,
    to: f32,
    since: Option<Instant>,
    /// how long it takes, ms
    ms: f32,
}

impl Default for Settle {
    fn default() -> Self {
        Self { from: 0.0, to: 0.0, since: None, ms: line::SETTLE }
    }
}

impl Settle {
    /// At 0, taking `ms` to go where it is sent.
    pub fn taking(ms: f32) -> Self {
        Self { ms, ..Self::default() }
    }
    fn length(&self) -> Duration {
        Duration::from_secs_f32(self.ms / 1000.0)
    }
    pub fn value(&self, now: Instant) -> f32 {
        match self.since {
            Some(at) => {
                let t = (now.saturating_duration_since(at).as_secs_f32() / self.length().as_secs_f32()).min(1.0);
                self.from + (self.to - self.from) * settle_curve(t)
            }
            None => self.to,
        }
    }
    pub fn go(&mut self, to: f32, now: Instant) {
        if to != self.to {
            self.from = self.value(now);
            self.to = to;
            self.since = Some(now);
        }
    }
    pub fn moving(&self, now: Instant) -> bool {
        self.since.is_some_and(|at| now.saturating_duration_since(at) < self.length())
    }
}

/// What Studio keeps besides what Music keeps for both looks.
pub struct State {
    /// The place in view (0 Genres, 1 Tapes) and where its white tile stands, sliding.
    pub place: usize,
    pub thumb: Motion,
    /// How far the tape line is held, 0 at rest to 1.
    pub held: Settle,
    /// Whether the screen last drawn shows drawings that boil, and a ring; the step of the boil
    /// and the ring's frame it showed; a step has come that it has not drawn.
    boiling: bool,
    ringing: bool,
    drawn: (u64, u64),
    pub due: bool,
    /// The grille still easing to its rest after its track stopped (it is drawn until it is there).
    easing: bool,
    /// Where a finger on the line last put the tape, and when: shown until the player has it.
    asked: Option<(u64, Instant)>,
    /// The track the screen last drawn showed as playing, and whether it played.
    shown: Option<String>,
    shown_playing: bool,
    /// The genre whose pill stands open (one at a time), and how far each pill is open (0 to 1,
    /// on its way for 380 ms): a genre by its place in `tapes::genres`.
    pub open: Option<usize>,
    folds: Vec<Settle>,
}

impl Default for State {
    fn default() -> Self {
        Self { place: 0, thumb: Motion::at(0.0), held: Settle::default(), boiling: false, ringing: false, drawn: (0, 0), due: false, easing: false, asked: None, shown: None, shown_playing: false, open: None, folds: Vec::new() }
    }
}

impl State {
    /// How far genre `g`'s pill is open now (0 shut, 1 open).
    fn fold(&self, g: usize, now: Instant) -> f32 {
        self.folds.get(g).map_or(0.0, |f| f.value(now))
    }
    fn folding(&self, now: Instant) -> bool {
        self.folds.iter().any(|f| f.moving(now))
    }
    /// Open genre `g`'s pill, or shut it when it is the open one; the one open before shuts.
    pub fn toggle(&mut self, g: usize, now: Instant) {
        if self.folds.len() <= g {
            self.folds.resize(g + 1, Settle::taking(FOLD_MS));
        }
        self.open = if self.open == Some(g) { None } else { Some(g) };
        for (i, f) in self.folds.iter_mut().enumerate() {
            f.go(if self.open == Some(i) { 1.0 } else { 0.0 }, now);
        }
    }
}

/// A thing on a Studio page that a finger can choose.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Spot {
    /// A tape (its place in `tapes::tapes`), a track of the list in view.
    Tape(usize),
    Track(usize),
    /// The dark key: Make a mixtape, Make a … tape.
    Make,
    PlayAll,
    /// (the first page) the search field; Favourites, and its heart key; a genre's pill (its
    /// head), and the agent's row in it; a title the search found (its place in the library)
    Field,
    Favs,
    FavPlay,
    Fold(usize),
    MakeGenre(usize),
    Found(usize),
}

/// A page: what is on it, where (x, y from the top of what scrolls, w, h), and how tall it is.
struct Page {
    spots: Vec<(Spot, f32, f32, f32, f32)>,
    height: f32,
}

fn mins(ms: u64) -> u64 {
    (ms as f64 / 60_000.0).round() as u64
}

fn summary(t: &tapes::Tape) -> String {
    format!("{} · {} tracks · {} min", t.genre, t.tracks.len(), mins(t.length_ms()))
}

fn body() -> Style {
    st::text_style()
}

/// The second ink (black at 56 %) laid over the ground it stands on: the faces draw opaque ink.
fn soft(ground: Color) -> Color {
    mix(ground, INK, 0.56)
}

/// A group's name and count (black at 44 %, on the white).
fn faint() -> Color {
    mix(st::GROUND, INK, 0.44)
}

/// The heart (music.js `HEART`: `M12 20.2 4.6 13a4.6 4.6 0 0 1 6.5-6.6l.9.9.9-.9a4.6 4.6 0 0 1
/// 6.5 6.6Z` on 24, its two arcs half circles) in a box `side` across at (x, y): filled with
/// `fill`, stroked with (ink, width on 24) round its edge; inks laid over what is under them with
/// their own alpha, so a translucent fill and stroke overlap as the browser draws them.
pub fn heart(cv: &mut Canvas, x: f32, y: f32, side: f32, fill: Option<Color>, stroke: Option<(Color, f32)>) {
    // the outline on 24, the arcs in 16 steps each
    let mut pts: Vec<(f32, f32)> = vec![(12.0, 20.2), (4.6, 13.0)];
    let arc = |pts: &mut Vec<(f32, f32)>, (ax, ay): (f32, f32), (bx, by): (f32, f32)| {
        let (cx, cy) = ((ax + bx) / 2.0, (ay + by) / 2.0);
        let r = ((bx - ax).hypot(by - ay)) / 2.0;
        let a0 = (ay - cy).atan2(ax - cx);
        for k in 1..=16 {
            let a = a0 + std::f32::consts::PI * k as f32 / 16.0;
            pts.push((cx + r * a.cos(), cy + r * a.sin()));
        }
    };
    arc(&mut pts, (4.6, 13.0), (11.1, 6.4));
    pts.push((12.0, 7.3));
    pts.push((12.9, 6.4));
    arc(&mut pts, (12.9, 6.4), (19.4, 13.0));
    let k = side / 24.0 * SCALE;
    let pts: Vec<(f32, f32)> = pts.iter().map(|&(px, py)| (x * SCALE + px * k, y * SCALE + py * k)).collect();
    let half = stroke.map_or(0.0, |(_, w)| w * k / 2.0);
    let (x0, x1) = ((x * SCALE + 3.0 * k - half - 1.0) as i32, (x * SCALE + 21.0 * k + half + 2.0) as i32);
    let (y0, y1) = ((y * SCALE + 5.5 * k - half - 1.0) as i32, (y * SCALE + 21.0 * k + half + 2.0) as i32);
    let clip = cv.clip();
    for py in y0.max(clip.y0)..y1.min(clip.y1) {
        for px in x0.max(clip.x0)..x1.min(clip.x1) {
            let (qx, qy) = (px as f32 + 0.5, py as f32 + 0.5);
            // inside (crossings) and the distance to the edge
            let (mut inside, mut dist) = (false, f32::MAX);
            for i in 0..pts.len() {
                let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
                if (a.1 > qy) != (b.1 > qy) && qx < a.0 + (qy - a.1) * (b.0 - a.0) / (b.1 - a.1) {
                    inside = !inside;
                }
                let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                let t = (((qx - a.0) * dx + (qy - a.1) * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0.0, 1.0);
                dist = dist.min((qx - a.0 - t * dx).hypot(qy - a.1 - t * dy));
            }
            if let Some(c) = fill {
                let cover = if inside { (dist + 0.5).min(1.0) } else { (0.5 - dist).max(0.0) };
                if cover > 0.0 {
                    cv.blend(px, py, c | 0xFF00_0000, cover * ((c >> 24) as f32 / 255.0));
                }
            }
            if let Some((c, _)) = stroke {
                let cover = (half - dist + 0.5).clamp(0.0, 1.0);
                if cover > 0.0 {
                    cv.blend(px, py, c | 0xFF00_0000, cover * ((c >> 24) as f32 / 255.0));
                }
            }
        }
    }
}

/// Words in the plain size at (x, top), cut to `w` as the reference's `text-overflow: ellipsis`
/// cuts them: letters go until the rest and "…" fit, a space before it kept.
fn words(f: &fp::Typography, cv: &mut Canvas, text: &str, x: f32, top: f32, w: f32, ink: Color) {
    let style = body();
    if f.width(style, text) <= w {
        return f.label(cv, style, text, x, top, ink);
    }
    let mut chars: Vec<char> = text.chars().collect();
    while !chars.is_empty() {
        chars.pop();
        let trial: String = chars.iter().chain(std::iter::once(&'…')).collect();
        if f.width(style, &trial) <= w {
            return f.label(cv, style, &trial, x, top, ink);
        }
    }
}

/// How wide a time is in figures of one width (`font-variant-numeric: tabular-nums`): every
/// digit takes the room of a 0.
fn tabular_width(f: &fp::Typography, text: &str) -> f32 {
    let zero = f.width(body(), "0");
    text.chars().map(|c| if c.is_ascii_digit() { zero } else { f.width(body(), c.encode_utf8(&mut [0; 4])) }).sum()
}

/// A time in figures of one width, from `x`: each digit in the middle of its room.
fn tabular(f: &fp::Typography, cv: &mut Canvas, text: &str, x: f32, top: f32, ink: Color) {
    let zero = f.width(body(), "0");
    let mut at = x;
    for c in text.chars() {
        let glyph = c.encode_utf8(&mut [0; 4]).to_string();
        let w = f.width(body(), &glyph);
        let room = if c.is_ascii_digit() { zero } else { w };
        f.label(cv, body(), &glyph, at + (room - w) / 2.0, top, ink);
        at += room;
    }
}

/// Motion reduced (Settings): the drawings do not boil, the ring stands still.
fn still() -> bool {
    fp::look().settings.is("reduce", "on")
}

/// Ink of the tile's picture (`.mx-gi`, `.mx-row canvas`: black).
const PICTURE: Color = INK;

impl Music {
    pub(super) fn studio() -> bool {
        st::on()
    }

    /// The screen's foot in Studio: the top of the mini player, else of the places (less the
    /// empty mini player's gap: `.mx-foot` is a grid of two).
    fn s_foot(s: &Scene) -> f32 {
        if s.current.is_some() { PLACES_Y - 4.0 - MINI_H } else { PLACES_Y - 4.0 }
    }

    /// The window that scrolls (screen y, top and bottom).
    pub(super) fn s_window(&self, s: &Scene) -> (f32, f32) {
        match s.view {
            View::Playlist(_) => (PAGE_TOP, 800.0),
            View::NowPlaying => (PAGE_TOP, PAGE_TOP),
            // (the search field's keyboard, while it is up, takes the foot)
            _ => (0.0, Self::s_foot(s).min(800.0 - keyboard::HEIGHT * self.up() - 8.0)),
        }
    }

    /// What a page holds, from the top of what scrolls.
    fn s_page(&self, s: &Scene) -> Page {
        let mut spots = Vec::new();
        let height;
        match s.view {
            View::Playlist(PlaylistKind::Genre(g)) => {
                let all = tapes::tapes(s.tracks);
                let mut y = 300.0 - PAGE_TOP;
                for (i, _) in all.iter().enumerate().filter(|(_, t)| t.genre == g.as_str()) {
                    spots.push((Spot::Tape(i), EDGE, y, 360.0 - 2.0 * EDGE, ROW_H));
                    y += ROW_H + st::gap();
                }
                // under the rows 24 (none: the line that says so), then the key
                let key = if spots.is_empty() { y + 20.0 + 24.0 } else { y - st::gap() + 24.0 };
                spots.push((Spot::Make, EDGE, key, 360.0 - 2.0 * EDGE, KEY_H));
                height = key + KEY_H + 24.0;
            }
            View::Playlist(kind) => {
                // (Favourites' head: the heart 112, its name and its line; Play at 300; none when
                // nothing is kept, the line that says how)
                let favs = matches!(kind, PlaylistKind::Favorites);
                let play = if favs { 300.0 } else { 320.0 } - PAGE_TOP;
                if !(favs && s.filtered.is_empty()) {
                    spots.push((Spot::PlayAll, EDGE, play, 360.0 - 2.0 * EDGE, KEY_H));
                }
                let first = play + KEY_H + 24.0;
                for n in 0..s.filtered.len() {
                    spots.push((Spot::Track(n), EDGE, first + n as f32 * (TRACK_H + st::gap()), 360.0 - 2.0 * EDGE, TRACK_H));
                }
                height = first + s.filtered.len() as f32 * (TRACK_H + st::gap()) - st::gap() + 24.0;
            }
            _ if self.st.place == 1 => {
                let n = tapes::tapes(s.tracks).len();
                for i in 0..n {
                    spots.push((Spot::Tape(i), EDGE, FIRST + i as f32 * (ROW_H + st::gap()), 360.0 - 2.0 * EDGE, ROW_H));
                }
                height = FIRST + n as f32 * (ROW_H + st::gap()) - st::gap() + 24.0;
            }
            _ => return self.s_first(s),
        }
        Page { spots, height }
    }

    /// The titles the search finds (a title, its tape or its genre has the words), at most 40
    /// (music.js `hits.slice(0, 40)`), as places in the library.
    fn s_found(&self, s: &Scene) -> Vec<usize> {
        let q = self.search.trim().to_lowercase();
        if q.is_empty() {
            return Vec::new();
        }
        let has = |v: &str| v.to_lowercase().contains(&q);
        (0..s.tracks.len()).filter(|&i| has(&s.tracks[i].title) || has(&tapes::tape_of(&s.tracks[i])) || has(tapes::genre_of(&s.tracks[i]))).take(40).collect()
    }

    /// How high genre `g`'s pill is open: its rows (a tape each, and the agent's) and the 8 under them.
    fn s_inner(all: &[tapes::Tape], genre: &str) -> f32 {
        let n = all.iter().filter(|t| t.genre == genre).count();
        (n + 1) as f32 * INNER_H + INNER_IN
    }

    /// The first page (`.mx-head`, `.mx-list`): the head, then either what the search finds or
    /// Favourites, the genres' pills (each as far open as it is now) and Make a mixtape.
    fn s_first(&self, s: &Scene) -> Page {
        let mut spots = vec![(Spot::Field, X, FIELD_TOP, W, st::FIELD_H)];
        let found = self.s_found(s);
        if !self.search.trim().is_empty() {
            // "N found", then the titles as rows 64 high
            let mut y = HEAD_END + 20.0 + 8.0 + st::gap();
            for &i in &found {
                spots.push((Spot::Found(i), X, y, W, FOUND_H));
                y += FOUND_H + st::gap();
            }
            let height = if found.is_empty() { HEAD_END + 20.0 } else { y - st::gap() } + 24.0;
            return Page { spots, height };
        }
        // Favourites, its heart key first (a touch on the key is the key's)
        spots.push((Spot::FavPlay, X + W - ROW_END - 44.0, HEAD_END + (ROW_H - 44.0) / 2.0, 44.0, 44.0));
        spots.push((Spot::Favs, X, HEAD_END, W, ROW_H));
        let now = violet::frame::time();
        let all = tapes::tapes(s.tracks);
        let mut y = HEAD_END + ROW_H + st::gap() + 20.0 + 20.0 + 8.0 + st::gap();
        for (g, name) in tapes::genres(s.tracks).iter().enumerate() {
            let open = self.st.fold(g, now);
            let inner = Self::s_inner(&all, name);
            spots.push((Spot::Fold(g), X, y, W, ROW_H));
            if open > 0.0 {
                // its rows, as far as the pill is open (what is not yet shown is not touched)
                let shown = y + ROW_H + inner * open;
                let mut r = y + ROW_H;
                for (i, _) in all.iter().enumerate().filter(|(_, t)| t.genre == *name) {
                    if r < shown {
                        spots.push((Spot::Tape(i), X + INNER_IN, r, W - 2.0 * INNER_IN, INNER_H.min(shown - r)));
                    }
                    r += INNER_H;
                }
                if r < shown {
                    spots.push((Spot::MakeGenre(g), X + INNER_IN, r, W - 2.0 * INNER_IN, INNER_H.min(shown - r)));
                }
            }
            y += ROW_H + inner * open + st::gap();
        }
        // Make a mixtape, 20 under the last pill
        let key = y + 20.0;
        spots.push((Spot::Make, X, key, W, KEY_H));
        Page { spots, height: key + KEY_H + 24.0 }
    }

    pub(super) fn s_most_scroll(&self, s: &Scene) -> f32 {
        let (top, bottom) = self.s_window(s);
        if *s.view == View::NowPlaying {
            return 0.0;
        }
        (self.s_page(s).height - (bottom - top)).max(0.0)
    }

    /// The round key at the top left of a page (back, or close on the player).
    fn round_hit(x: f32, y: f32) -> bool {
        x < 12.0 + 44.0 + 12.0 && (36.0..96.0).contains(&y)
    }

    pub(super) fn s_hit(&self, s: &Scene, x: f32, y: f32) -> Option<Hit> {
        if *s.view == View::NowPlaying {
            let d = deck();
            if Self::round_hit(x, y) {
                return Some(Hit::Close);
            }
            // (9 Dec) the heart at the top right keeps the title
            if x >= 360.0 - 12.0 - 44.0 - 12.0 && (36.0..96.0).contains(&y) && s.current.is_some() {
                return Some(Hit::PlayerHeart);
            }
            if (d.keys - 4.0..d.keys + 88.0).contains(&y) {
                return Some(if x < 129.0 { Hit::Prev } else if x >= 231.0 { Hit::Next } else { Hit::Play });
            }
            return None;
        }
        let page = matches!(s.view, View::Playlist(_));
        if page && Self::round_hit(x, y) {
            return Some(Hit::Back);
        }
        if !(EDGE..360.0 - EDGE).contains(&x) {
            return None;
        }
        if !page {
            if (PLACES_Y..PLACES_Y + st::PLACES_H).contains(&y) {
                return Some(Hit::Place(st::place_at(x, PLACES.len())));
            }
            if s.current.is_some() && (PLACES_Y - 4.0 - MINI_H..PLACES_Y - 4.0).contains(&y) {
                return Some(if x >= 360.0 - SIDE - 10.0 - 44.0 - 6.0 { Hit::MiniKey } else { Hit::Mini });
            }
        }
        let (top, bottom) = self.s_window(s);
        if y < top || y >= bottom {
            return None;
        }
        let at = y - top + self.scroll.offset();
        let page = self.s_page(s);
        let n = page.spots.iter().position(|&(_, sx, sy, w, h)| x >= sx && x < sx + w && at >= sy && at < sy + h)?;
        Some(match page.spots[n].0 {
            Spot::Make => Hit::Generate,
            Spot::PlayAll => Hit::PlayAll,
            Spot::Field => Hit::Search,
            Spot::Track(row) => Hit::Row(row),
            _ => Hit::Item(n),
        })
    }

    /// Where the tape line puts the tape for a finger at `x`.
    fn s_line_ms(x: f32, s: &Scene) -> u64 {
        let length = s.current.map_or(0, |t| t.duration_ms) as f32;
        (((x - LINE_X) / LINE_W).clamp(0.0, 1.0) * length) as u64
    }

    pub(super) fn s_drag_at(&self, s: &Scene, x: f32, y: f32) -> Drag {
        if *s.view == View::NowPlaying {
            let d = deck();
            return if y >= d.volume - 8.0 {
                Drag::Volume
            } else if (d.line - 12.0..d.line + 50.0).contains(&y) && s.current.is_some() {
                Drag::Scale(Self::s_line_ms(x, s))
            } else if y >= d.face.0 && y < d.face.1 {
                Drag::Grille
            } else if y < PAGE_TOP {
                Drag::Handle
            } else {
                Drag::None
            };
        }
        let (top, bottom) = self.s_window(s);
        if y >= top && y < bottom { Drag::Scroll } else { Drag::None }
    }

    /// The volume a finger at `x` asks for: across the key of the page, 0 to 15.
    pub(super) fn s_volume_at(x: f32) -> u32 {
        (((x - SIDE) / (360.0 - 2.0 * SIDE)).clamp(0.0, 1.0) * 15.0).round() as u32
    }

    /// The tape line held (a finger on it) or let go: it thickens, its knob comes up, the time
    /// turns black; let go, all of it settles back.
    pub(super) fn s_hold_line(&mut self, on: bool) {
        self.st.held.go(if on { 1.0 } else { 0.0 }, violet::frame::time());
    }

    /// What a chosen spot asks for; a place is Studio's own business.
    pub(super) fn s_action(&mut self, hit: Hit, s: &Scene) -> Option<super::Action> {
        use super::Action;
        Some(match hit {
            Hit::Place(i) => {
                if i != self.st.place {
                    self.st.place = i;
                    // (9 Dec, the iOS audit) chosen again mid-slide, the white tile turns from where
                    // it has got to with the speed it has there, as Missions' does, not from rest
                    let now = violet::frame::time();
                    self.st.thumb.advance(now, &spring::MOVE, 0.002);
                    let speed = self.st.thumb.velocity;
                    self.st.thumb.to(i as f32, speed);
                    self.scroll.set(0.0);
                    fp::feel::haptic("tick");
                }
                return None;
            }
            Hit::Item(n) => match self.s_page(s).spots.get(n)?.0 {
                Spot::Fold(g) => {
                    // a pill opens in place, or shuts; the one open before shuts
                    fp::feel::haptic("tick");
                    self.st.toggle(g, violet::frame::time());
                    return None;
                }
                Spot::MakeGenre(g) => Action::Ask(format!("Make me a mixtape of {}", tapes::genres(s.tracks).get(g)?)),
                Spot::Favs => Action::OpenFavorites,
                Spot::FavPlay => Action::PlayFavourites,
                Spot::Found(i) => Action::PlayTrack(s.tracks.get(i)?.id.clone()),
                Spot::Tape(t) => {
                    let all = tapes::tapes(s.tracks);
                    let t = all.get(t)?;
                    Action::OpenTape(t.genre.to_owned(), t.name.clone())
                }
                _ => return None,
            },
            Hit::PlayAll => Action::PlayRow(0),
            Hit::Generate => Action::Ask(match s.view {
                View::Playlist(PlaylistKind::Genre(g)) => format!("Make me a mixtape of {g}"),
                _ => "Make me a new mixtape".into(),
            }),
            _ => return None,
        })
    }

    /// Let Studio's own movements move on; say whether a boil step or a ring frame is due.
    pub(super) fn s_tick(&mut self, now: Instant) {
        self.st.thumb.advance(now, &spring::MOVE, 0.002);
        let t = now.saturating_duration_since(self.began).as_secs_f64();
        let (boil, ring) = ((t * sketch::TICKS as f64) as u64, (t * RING_FPS as f64) as u64);
        self.st.due = (self.st.boiling && boil != self.st.drawn.0) || (self.st.ringing && ring != self.st.drawn.1);
    }

    pub(super) fn s_moving(&self) -> bool {
        let now = violet::frame::time();
        self.st.thumb.moving() || self.st.held.moving(now) || self.st.easing || self.st.folding(now)
    }

    /// How long until the next boil step or ring frame, when one is on the screen.
    pub(super) fn s_wait(&self) -> Option<Duration> {
        let t = violet::frame::time().saturating_duration_since(self.began).as_secs_f64();
        let next = |fps: f64| Duration::from_secs_f64(((t * fps).floor() + 1.0) / fps - t);
        [self.st.boiling.then(|| next(sketch::TICKS as f64)), self.st.ringing.then(|| next(RING_FPS as f64))].into_iter().flatten().min()
    }

    /// A boil step or a ring frame is due (a frame is wanted at the panel's next).
    pub fn live_due(&self) -> bool {
        Self::studio() && self.st.due
    }

    /// Only a boil step or a ring frame is due, or (while a track plays) its pictures have a
    /// new frame: nothing else on the screen has changed. Not on the player (it has its own).
    pub fn live_only(&self, s: &Scene) -> bool {
        let same = self.st.shown.as_deref() == s.current.map(|t| t.id.as_str()) && self.st.shown_playing == s.playing;
        Self::studio() && *s.view != View::NowPlaying && same && (self.st.due || s.playing) && !self.animating() && self.pressed.is_none() && self.down.is_none()
    }

    // ------------------------------------------------------------ drawing

    /// Seconds since Music began, on the panel's grid; still (0) when motion is reduced.
    fn seconds(&self) -> f64 {
        if still() {
            return 0.0;
        }
        violet::frame::time().saturating_duration_since(self.began).as_secs_f64()
    }

    pub(super) fn s_paint(&mut self, cv: &mut Canvas, s: &Scene) {
        st::page(cv);
        self.st.boiling = false;
        self.st.ringing = false;
        match s.view {
            View::NowPlaying => self.s_player(cv, s),
            View::Playlist(_) => self.s_page_over(cv, s),
            _ => self.s_root(cv, s),
        }
        let t = self.seconds();
        self.st.drawn = ((t * sketch::TICKS as f64) as u64, (t * RING_FPS as f64) as u64);
        self.st.due = false;
        self.st.shown = s.current.map(|t| t.id.clone());
        self.st.shown_playing = s.playing;
        fp::home_indicator(cv);
    }

    /// Only what boils and what rings, drawn again where it stands, and shown.
    pub fn live_frame(&mut self, cv: &mut Canvas, s: &Scene, screen: &mut violet::Screen) {
        let t = self.seconds();
        let now = ((t * sketch::TICKS as f64) as u64, (t * RING_FPS as f64) as u64);
        let (boil, ring) = (self.st.boiling && now.0 != self.st.drawn.0, self.st.ringing && now.1 != self.st.drawn.1);
        let (top, bottom) = self.s_window(s);
        let off = fp::snap(self.scroll.offset());
        let page = self.s_page(s);
        // the rows of what changes: the drawings at a step of the boil, the ring at its frame
        let mut rows: Vec<(f32, f32)> = Vec::new();
        for &(spot, x, y, w, h) in &page.spots {
            let y = top + y - off;
            if y + h <= top || y >= bottom {
                continue;
            }
            match spot {
                // a pill's sketch; the agent's ring in an open pill's last row
                Spot::Fold(_) if boil => rows.push((y + 16.0, SKETCH)),
                Spot::MakeGenre(_) if ring => rows.push((y + (INNER_H - RING_SM) / 2.0, RING_SM)),
                Spot::Make if ring => {
                    let (_, ry, _, rh) = self.s_ring_box(x, y, w, h, s);
                    rows.push((ry, rh));
                }
                _ => {}
            }
        }
        if let (View::Playlist(PlaylistKind::Genre(_)), true) = (s.view, boil) {
            rows.push((top + 8.0 - off, 112.0));
        }
        // while a track plays its pictures live: the tape's row (Tapes, a genre), the mini player
        let mut foot = None;
        if let (true, Some(c)) = (s.playing, s.current) {
            let all = tapes::tapes(s.tracks);
            for &(spot, _, y, _, h) in &page.spots {
                let y = top + y - off;
                if let Spot::Tape(i) = spot {
                    if y + h > top && y < bottom && all.get(i).is_some_and(|t| t.holds(c)) {
                        // (a tape's row in an open pill has its picture 36, 12 down)
                        rows.push(if self.st.place == 0 && !matches!(s.view, View::Playlist(_)) { (y + 12.0, 36.0) } else { (y + (ROW_H - 44.0) / 2.0, 44.0) });
                    }
                }
            }
            if !matches!(s.view, View::Playlist(_)) {
                foot = Some(fp::bounds(0.0, PLACES_Y - 4.0 - MINI_H + 12.0, 360.0, 40.0));
            }
        }
        // bands the width of the screen (one copy on the GPU, perf-9), the rows of a band joined
        let mut bands: Vec<Rect> = Vec::new();
        let window = fp::bounds(0.0, top, 360.0, bottom - top);
        for (y, h) in rows {
            let r = fp::bounds(0.0, y - 1.0, 360.0, h + 2.0).intersect(window);
            if r.is_empty() {
                continue;
            }
            match bands.iter_mut().find(|b| b.y0 <= r.y1 && r.y0 <= b.y1) {
                Some(b) => *b = b.union(r),
                None => bands.push(r),
            }
        }
        bands.extend(foot);
        let (clip, drawn) = (cv.clip(), self.st.drawn);
        for b in &bands {
            cv.set_clip(*b);
            self.s_paint(cv, s);
        }
        cv.set_clip(clip);
        self.st.drawn = (if boil { now.0 } else { drawn.0 }, if ring { now.1 } else { drawn.1 });
        self.st.due = false;
        for b in bands {
            screen.show(cv, b);
        }
    }

    /// Where the ring stands in a dark key with words (the key's own centring).
    fn s_ring_box(&self, x: f32, y: f32, w: f32, h: f32, s: &Scene) -> (f32, f32, f32, f32) {
        let word = self.s_make_word(s);
        let tw = self.k.f.width(body(), &word);
        let left = x + (w - RING - 10.0 - tw) / 2.0;
        (left, y + (h - RING) / 2.0, RING, RING)
    }

    fn s_make_word(&self, s: &Scene) -> String {
        match s.view {
            View::Playlist(PlaylistKind::Genre(g)) => format!("Make a {g} tape"),
            _ => "Make a mixtape".into(),
        }
    }

    /// A dark key of a page (`.mx-key.is-dark`): 63 high, its mark and its words (14/20) centred.
    #[allow(clippy::too_many_arguments)]
    fn s_key(&self, cv: &mut Canvas, x: f32, y: f32, w: f32, word: &str, mark: f32, pressed: bool, draw_mark: impl FnOnce(&mut Canvas, f32, f32, f32)) {
        cv.round_rect(st::rect(x, y, w, KEY_H), KEY_RADIUS * SCALE, if pressed { KEY_PRESSED } else { KEY });
        let tw = self.k.f.width(body(), word);
        let left = x + (w - mark - 10.0 - tw) / 2.0;
        draw_mark(cv, left, y + (KEY_H - mark) / 2.0, mark);
        self.k.f.label(cv, body(), word, left + mark + 10.0, y + ((KEY_H - 20.0) / 2.0).round(), ON_KEY);
    }

    fn s_ring_key(&self, cv: &mut Canvas, x: f32, y: f32, w: f32, word: &str, pressed: bool) {
        let t = self.seconds();
        self.s_key(cv, x, y, w, word, RING, pressed, |cv, left, top, side| {
            ring::draw(cv, left + side / 2.0, top + side / 2.0, side, ring::Mode::Hand, t, ON_KEY);
        });
    }

    /// A genre's drawing, boiling: the browser's pixels at the seed of its noise at this moment.
    fn s_drawing(&mut self, cv: &mut Canvas, name: &str, x: f32, y: f32, side: f32) {
        let seed = sketch::seed_at(self.seconds(), sketch::phase(name));
        sketch::draw(cv, name, seed, x, y, side, PICTURE);
        self.st.boiling = !still();
    }

    /// The fade above the foot, by the one rule of every foot (fp::studio::foot_edge: whole
    /// until 28 over the window's foot, faded over 16, the last 12 plain), within the clip.
    fn s_fade(cv: &mut Canvas, bottom: f32) {
        fp::studio::foot_edge(cv, bottom);
    }

    /// The root: the place in view, its name scrolling with it, the mini player, the places.
    fn s_root(&mut self, cv: &mut Canvas, s: &Scene) {
        let (top, bottom) = self.s_window(s);
        // a pill shutting near the page's end leaves it shorter: the page keeps to its end as it
        // shrinks (as the browser keeps its scroll inside what there is), unless a finger or a
        // throw carries it
        let most = self.s_most_scroll(s);
        if self.scroll.offset() > most && !self.scroll.moving() && self.down.is_none() {
            self.scroll.set(most);
        }
        let off = fp::snap(self.scroll.offset());
        let clip = cv.clip();
        cv.set_clip(clip.intersect(fp::bounds(0.0, top, 360.0, bottom - top)));
        let shift = cv.shift_by(-fp::px(off));
        let f = &self.k.f;
        let name = if self.st.place == 0 { "Music" } else { "Tapes" };
        f.label_mid(cv, fp::t().title, name, 0.0, 360.0, top + NAME_TOP - off, INK);
        let page = self.s_page(s);
        let (genres, all) = (tapes::genres(s.tracks), tapes::tapes(s.tracks));
        if self.st.place == 0 {
            self.s_head(cv, s, top - off);
        }
        let now = violet::frame::time();
        for (n, &(spot, x, y, w, h)) in page.spots.iter().enumerate() {
            let y = top + y - off;
            // (a pill's rows stand in its own box, drawn with it)
            if y + h <= top || y >= bottom || matches!(spot, Spot::MakeGenre(_)) || (self.st.place == 0 && matches!(spot, Spot::Tape(_))) {
                continue;
            }
            let held = self.pressed == Some(Hit::Item(n));
            match spot {
                Spot::Tape(t) => self.s_tape_row(cv, s, &all[t], x, y, held),
                Spot::Make => self.s_ring_key(cv, x, y, w, "Make a mixtape", self.pressed == Some(Hit::Generate)),
                Spot::Favs => {
                    let key = page.spots.iter().position(|p| p.0 == Spot::FavPlay).is_some_and(|k| self.pressed == Some(Hit::Item(k)));
                    self.s_favs_row(cv, s, y, held, key);
                }
                Spot::Fold(g) => {
                    let open = self.st.fold(g, now);
                    let inner = Self::s_inner(&all, genres[g]);
                    self.s_pill(cv, s, &page, g, genres[g], &all, y, ROW_H + inner * open, open, held);
                }
                Spot::Found(i) => self.s_found_row(cv, &s.tracks[i], y, held),
                _ => {}
            }
            if spot == Spot::Make {
                self.st.ringing = !still();
            }
        }
        let f = &self.k.f;
        if self.st.place == 0 && !self.search.trim().is_empty() {
            // what the search found: "N found", 20 in
            let n = self.s_found(s).len();
            words(f, cv, &format!("{n} found"), X + GROUP_IN, top + HEAD_END - off, 200.0, faint());
        } else if self.st.place == 0 {
            // Genres, and how many, 20 under Favourites
            let g = top + HEAD_END + ROW_H + st::gap() + 20.0 - off;
            words(f, cv, "Genres", X + GROUP_IN, g, 200.0, faint());
            f.label_end(cv, body(), &genres.len().to_string(), X + W - GROUP_END, g, faint());
        }
        cv.set_shift_y(shift);
        Self::s_fade(cv, bottom);
        cv.set_clip(clip);
        if s.current.is_some() {
            self.s_mini(cv, s, PLACES_Y - 4.0 - MINI_H);
        }
        self.s_places(cv);
        if self.typing || self.keys.moving() {
            // the keyboard of the search field, over the foot
            self.keys.draw(cv, self.k.fonts());
        }
    }

    /// The first page's head (`.mx-head`): the figure (the number of titles), what it counts, the
    /// search field with its magnifier, what is typed in it and the caret.
    fn s_head(&self, cv: &mut Canvas, s: &Scene, top: f32) {
        let f = &self.k.f;
        let figure = Style { tracking_em: -0.01, ..fp::t().readout_xl };
        f.label_mid(cv, figure, &s.tracks.len().to_string(), 0.0, 360.0, top + FIGURE_TOP, INK);
        let counts = format!("titles · {} tapes", tapes::tapes(s.tracks).len());
        f.label_mid(cv, body(), &counts, 0.0, 360.0, top + COUNTS_TOP, soft(st::GROUND));
        // the field (`.mx-head .mx-field`): the tile's grey (a step deeper with the caret in it),
        // the magnifier 20 across 18 in (black at 56 %), its words 46 in
        let y = top + FIELD_TOP;
        let ground = if self.typing { PRESSED } else { TILE };
        cv.round_rect(st::rect(X, y, W, st::FIELD_H), KEY_RADIUS * SCALE, ground);
        let k = 20.0 / 24.0;
        let (mx, my) = (X + 18.0, y + (st::FIELD_H - 20.0) / 2.0);
        let ink = soft(ground);
        cv.ring((mx + 10.5 * k) * SCALE, (my + 10.5 * k) * SCALE, 6.5 * k * SCALE, 1.6 * k * SCALE, ink);
        cv.line((mx + 15.5 * k) * SCALE, (my + 15.5 * k) * SCALE, (mx + 20.0 * k) * SCALE, (my + 20.0 * k) * SCALE, 1.6 * k * SCALE, ink);
        let (text, ink) = if self.search.is_empty() { ("Search music", soft(ground)) } else { (self.search.as_str(), INK) };
        // (an input centres its line of `normal` height: half a point under a line of 20's)
        words(f, cv, text, X + 46.0, y + (st::FIELD_H - 20.0) / 2.0 + 0.5, W - 46.0 - 20.0, ink);
        if self.typing {
            let x = X + 46.0 + if self.search.is_empty() { 0.0 } else { f.width(body(), &self.search) };
            cv.fill(st::rect(x, y + 15.0, 1.5, 22.0), INK);
        }
    }

    /// Favourites (`.mx-fav`): a row of the list, how many and how long, and the black heart key
    /// that plays them.
    fn s_favs_row(&self, cv: &mut Canvas, s: &Scene, y: f32, held: bool, key: bool) {
        let fill = if held { PRESSED } else { TILE };
        cv.round_rect(st::rect(X, y, W, ROW_H), ROW_RADIUS * SCALE, fill);
        let favs = tapes::favorite_indices(s.tracks);
        let ms: u64 = favs.iter().map(|&i| s.tracks[i].duration_ms).sum();
        let room = W - ROW_IN - ROW_END - 44.0 - 16.0;
        words(&self.k.f, cv, "Favourites", X + ROW_IN, y + 23.0, room, INK);
        words(&self.k.f, cv, &format!("{} {} · {} min", favs.len(), if favs.len() == 1 { "title" } else { "titles" }, mins(ms)), X + ROW_IN, y + 43.0, room, soft(fill));
        let (cx, cy) = (X + W - ROW_END - 22.0, y + ROW_H / 2.0);
        cv.circle(cx * SCALE, cy * SCALE, 22.0 * SCALE, if key { KEY_PRESSED } else { KEY });
        heart(cv, cx - 10.0, cy - 10.0, 20.0, Some(ON_KEY), Some((ON_KEY, 1.6)));
    }

    /// A genre's pill (`.mx-pill`) `h` high now (its head, and as much of its rows as it is open):
    /// the name and how many tapes and titles, its sketch boiling, the chevron turned as far as
    /// it is open; under its head the tapes, a hairline between, and the agent's row.
    #[allow(clippy::too_many_arguments)]
    fn s_pill(&mut self, cv: &mut Canvas, s: &Scene, page: &Page, g: usize, name: &str, all: &[tapes::Tape], y: f32, h: f32, open: f32, held: bool) {
        cv.round_rect(st::rect(X, y, W, h), ROW_RADIUS * SCALE, TILE);
        if held {
            cv.round_rect(st::rect(X, y, W, ROW_H), ROW_RADIUS * SCALE, PRESSED);
        }
        let fill = if held { PRESSED } else { TILE };
        let mine: Vec<&tapes::Tape> = all.iter().filter(|t| t.genre == name).collect();
        let titles: usize = mine.iter().map(|t| t.tracks.len()).sum();
        let room = SKETCH_X - 14.0 - X - ROW_IN;
        words(&self.k.f, cv, name, X + ROW_IN, y + 23.0, room, INK);
        let n = mine.len();
        words(&self.k.f, cv, &format!("{n} {} · {titles} titles", if n == 1 { "tape" } else { "tapes" }), X + ROW_IN, y + 43.0, room, soft(fill));
        self.s_drawing(cv, name, SKETCH_X, y + 16.0, SKETCH);
        // the chevron (`m2 2 6 6-6 6` on 10 × 16), turned a quarter as the pill opens
        let (cx, cy) = (X + W - ROW_END - 5.0, y + ROW_H / 2.0);
        let a = open * std::f32::consts::FRAC_PI_2;
        let p = |x: f32, y: f32| ((cx + x * a.cos() - y * a.sin()) * SCALE, (cy + x * a.sin() + y * a.cos()) * SCALE);
        let ((x0, y0), (x1, y1), (x2, y2)) = (p(-3.0, -6.0), p(3.0, 0.0), p(-3.0, 6.0));
        let ink = mix(fill, INK, 0.32);
        let _ = CHEVRON;
        cv.line(x0, y0, x1, y1, 1.6 * SCALE, ink);
        cv.line(x1, y1, x2, y2, 1.6 * SCALE, ink);
        if h <= ROW_H {
            return;
        }
        // its rows, cut by the pill as it opens
        let clip = cv.clip();
        cv.set_clip(clip.intersect(st::rect(X, y + ROW_H, W, h - ROW_H)));
        let (ix, iw) = (X + INNER_IN, W - 2.0 * INNER_IN);
        let pressed = self.pressed;
        let pressed_at = |spot: Spot| page.spots.iter().position(|p| p.0 == spot).is_some_and(|k| pressed == Some(Hit::Item(k)));
        let mut r = y + ROW_H;
        let tapes_here: Vec<usize> = all.iter().enumerate().filter(|(_, t)| t.genre == name).map(|(i, _)| i).collect();
        for (k, &i) in tapes_here.iter().enumerate() {
            let t = &all[i];
            let down = pressed_at(Spot::Tape(i));
            if down {
                cv.round_rect(st::rect(ix, r, iw, INNER_H), 16.0 * SCALE, INNER_PRESSED);
            }
            if k > 0 {
                cv.fill(st::rect(ix + 12.0, r, iw - 24.0, 1.0), HAIRLINE);
            }
            let ground = if down { INNER_PRESSED } else { TILE };
            let room = iw - 12.0 - 12.0 - 36.0 - 12.0;
            words(&self.k.f, cv, &t.name, ix + 12.0, r + 10.0, room, INK);
            words(&self.k.f, cv, &format!("{} titles · {} min", t.tracks.len(), mins(t.length_ms())), ix + 12.0, r + 30.0, room, soft(ground));
            let shown = s.current.filter(|c| t.holds(c)).unwrap_or(t.tracks[0]);
            self.grille(cv, shown, s, ix + iw - 12.0 - 36.0, r + 12.0, 36.0, 13, PICTURE);
            r += INNER_H;
        }
        // the agent's row: its ring and "Make a … tape"
        let down = pressed_at(Spot::MakeGenre(g));
        if down {
            cv.round_rect(st::rect(ix, r, iw, INNER_H), 16.0 * SCALE, INNER_PRESSED);
        }
        if !tapes_here.is_empty() {
            cv.fill(st::rect(ix + 12.0, r, iw - 24.0, 1.0), HAIRLINE);
        }
        ring::draw(cv, ix + 12.0 + RING_SM / 2.0, r + INNER_H / 2.0, RING_SM, ring::Mode::Hand, self.seconds(), INK);
        self.st.ringing = !still();
        words(&self.k.f, cv, &format!("Make a {name} tape"), ix + 12.0 + RING_SM + 10.0, r + 20.0, iw - 12.0 - RING_SM - 10.0 - 12.0, INK);
        cv.set_clip(clip);
    }

    /// A title the search found (`.mx-row`, 64 high): its name over its tape, its length at the right.
    fn s_found_row(&self, cv: &mut Canvas, t: &Track, y: f32, held: bool) {
        let fill = if held { PRESSED } else { TILE };
        cv.round_rect(st::rect(X, y, W, FOUND_H), ROW_RADIUS * SCALE, fill);
        let length = time(t.duration_ms);
        let right = X + W - ROW_END;
        let lw = self.k.f.width(body(), &length);
        let room = right - lw - 16.0 - X - ROW_IN;
        words(&self.k.f, cv, &t.title, X + ROW_IN, y + 12.0, room, INK);
        words(&self.k.f, cv, &tapes::tape_of(t), X + ROW_IN, y + 32.0, room, soft(fill));
        self.k.f.label_end(cv, body(), &length, right, y + 22.0, soft(fill));
    }

    /// A tape (`.mx-row`): its name, "genre · N tracks · M min", its picture at the right.
    fn s_tape_row(&mut self, cv: &mut Canvas, s: &Scene, t: &tapes::Tape, x: f32, y: f32, held: bool) {
        let here = s.current.filter(|c| t.holds(c));
        let fill = if held { PRESSED } else if here.is_some() { NOW } else { TILE };
        cv.round_rect(st::rect(x, y, 360.0 - 2.0 * EDGE, ROW_H), ROW_RADIUS * SCALE, fill);
        let room = 360.0 - 2.0 * EDGE - IN - 21.0 - 44.0 - 16.0;
        words(&self.k.f, cv, &t.name, x + IN, y + 23.0, room, INK);
        words(&self.k.f, cv, &summary(t), x + IN, y + 43.0, room, soft(fill));
        // the tape that plays shows what plays; the others the picture of their first track
        let shown = here.unwrap_or(t.tracks[0]);
        self.grille(cv, shown, s, x + 360.0 - 2.0 * EDGE - 21.0 - 44.0, y + (ROW_H - 44.0) / 2.0, 44.0, 13, PICTURE);
    }

    /// What plays, over the places (`.mx-mini`): its picture, its name over its tape, a black disc.
    fn s_mini(&mut self, cv: &mut Canvas, s: &Scene, y: f32) {
        let Some(t) = s.current else { return };
        let pressed = self.pressed == Some(Hit::Mini);
        // (9 Dec) 12 from the screen's sides, as the places under it: its picture 14 in, its words
        // 54 in, its disc 10 from its end
        cv.round_rect(st::rect(SIDE, y, 360.0 - 2.0 * SIDE, MINI_H), ROW_RADIUS * SCALE, if pressed { PRESSED } else { TILE });
        self.grille(cv, t, s, SIDE + 14.0, y + 12.0, 40.0, 13, PICTURE);
        let (text, disc) = (SIDE + 68.0, 360.0 - SIDE - 10.0 - 22.0);
        let room = disc - 22.0 - 14.0 - text;
        words(&self.k.f, cv, &t.title, text, y + 12.0, room, INK);
        words(&self.k.f, cv, &tapes::tape_of(t), text, y + 32.0, room, soft(if pressed { PRESSED } else { TILE }));
        let key = self.pressed == Some(Hit::MiniKey);
        cv.circle(disc * SCALE, (y + 32.0) * SCALE, 22.0 * SCALE, if key { KEY_PRESSED } else { KEY });
        fp::icon(cv, if s.playing { "pause" } else { "play" }, disc - 10.0, y + 22.0, 20.0, ON_KEY);
    }

    /// The places at the foot (`.mx-seg`): a grey container 56 high, the chosen place a white tile
    /// 4 in that slides on its spring, its word in ink, the other's in the second ink.
    fn s_places(&self, cv: &mut Canvas) {
        let (x, w) = (SIDE, 360.0 - 2.0 * SIDE);
        cv.round_rect(st::rect(x, PLACES_Y, w, st::PLACES_H), ROW_RADIUS * SCALE, TILE);
        let cell = (w - 8.0) / PLACES.len() as f32;
        let at = st::at(x + 4.0 + cell * self.st.thumb.value);
        cv.round_rect(st::rect(at, PLACES_Y + 4.0, cell, st::PLACES_H - 8.0), KEY_RADIUS * SCALE, st::GROUND);
        let style = body();
        for (i, word) in PLACES.iter().enumerate() {
            let left = x + 4.0 + cell * i as f32;
            // the word's ground: white where the tile stands under it, else the container's grey
            let under = ((at - left).abs() / cell).min(1.0);
            let ink = if i == self.st.place { INK } else { soft(mix(st::GROUND, TILE, under)) };
            let tw = self.k.f.width(style, word);
            self.k.f.label(cv, style, word, left + (cell - tw) / 2.0, PLACES_Y + ((st::PLACES_H - 20.0) / 2.0).round(), ink);
        }
    }

    /// The round key at the top left of a page (`.mxp-round`) with its chevron.
    fn s_round(&self, cv: &mut Canvas, glyph: &str, hit: Hit) {
        st::round_key(cv, 12.0, 44.0, self.pressed == Some(hit));
        fp::icon(cv, glyph, 24.0, 56.0, 20.0, INK);
    }

    /// A genre's page or a tape's (`.mxp` from the right): back, the head, the rows, the key.
    fn s_page_over(&mut self, cv: &mut Canvas, s: &Scene) {
        let View::Playlist(kind) = s.view else { return };
        let (top, bottom) = self.s_window(s);
        let off = fp::snap(self.scroll.offset());
        let clip = cv.clip();
        cv.set_clip(clip.intersect(fp::bounds(0.0, top, 360.0, bottom - top)));
        let shift = cv.shift_by(-fp::px(off));
        let all = tapes::tapes(s.tracks);
        let head = top - off;
        let title = fp::t().title;
        let mid = |f: &fp::Typography, cv: &mut Canvas, style: Style, text: &str, y: f32, ink: Color| {
            let w = f.width(style, text);
            f.label(cv, style, &f.fit(style, text, 344.0), (360.0 - w.min(344.0)) / 2.0, y, ink);
        };
        match kind {
            PlaylistKind::Genre(g) => {
                self.s_drawing(cv, g, 124.0, head + 8.0, 112.0);
                let n = all.iter().filter(|t| t.genre == g.as_str()).count();
                mid(&self.k.f, cv, title, g, head + 140.0, INK);
                mid(&self.k.f, cv, body(), &format!("{n} tapes"), head + 164.0, soft(st::GROUND));
                if n == 0 {
                    mid(&self.k.f, cv, body(), "No tapes yet", head + 212.0 - 8.0, soft(st::GROUND));
                }
            }
            PlaylistKind::Favorites => {
                // (music.js `mxFavs`) the heart 88 in the soft ink in a box of 112, the name, how many
                heart(cv, 180.0 - 44.0, head + 8.0 + 12.0, 88.0, Some(0x8F00_0000), Some((0x8F00_0000, 1.0)));
                mid(&self.k.f, cv, title, "Favourites", head + 140.0, INK);
                let ms: u64 = s.filtered.iter().map(|&i| s.tracks[i].duration_ms).sum();
                mid(&self.k.f, cv, body(), &format!("{} titles · {} min", s.filtered.len(), mins(ms)), head + 164.0, soft(st::GROUND));
                if s.filtered.is_empty() {
                    mid(&self.k.f, cv, body(), "Tap the heart in the player to keep a title here", head + 212.0, soft(st::GROUND));
                }
            }
            PlaylistKind::Tape(genre, name) => {
                if let Some(t) = all.iter().find(|t| t.genre == genre.as_str() && &t.name == name) {
                    self.grille(cv, t.tracks[0], s, 114.0, head + 8.0, 132.0, 13, PICTURE);
                    mid(&self.k.f, cv, title, &t.name, head + 160.0, INK);
                    mid(&self.k.f, cv, body(), &summary(t), head + 184.0, soft(st::GROUND));
                }
            }
            _ => {}
        }
        let page = self.s_page(s);
        for (n, &(spot, x, y, w, h)) in page.spots.iter().enumerate() {
            let y = top + y - off;
            if y + h <= top || y >= bottom {
                continue;
            }
            match spot {
                Spot::Tape(t) => self.s_tape_row(cv, s, &all[t], x, y, self.pressed == Some(Hit::Item(n))),
                Spot::Make => {
                    let word = self.s_make_word(s);
                    self.s_ring_key(cv, x, y, w, &word, self.pressed == Some(Hit::Generate));
                    self.st.ringing = !still();
                }
                Spot::PlayAll => {
                    self.s_key(cv, x, y, w, "Play", 20.0, self.pressed == Some(Hit::PlayAll), |cv, left, top, side| fp::icon(cv, "play", left, top, side, ON_KEY));
                }
                Spot::Track(row) => {
                    let Some(&i) = s.filtered.get(row) else { continue };
                    let t = &s.tracks[i];
                    let now = s.current.is_some_and(|c| c.id == t.id);
                    let fill = if self.pressed == Some(Hit::Row(row)) { PRESSED } else if now { NOW } else { TILE };
                    cv.round_rect(st::rect(x, y, w, h), ROW_RADIUS * SCALE, fill);
                    let length = time(t.duration_ms);
                    let right = x + w - 21.0;
                    let lw = self.k.f.width(body(), &length);
                    if matches!(kind, PlaylistKind::Favorites) {
                        // a favourite: its name over its tape
                        words(&self.k.f, cv, &t.title, x + IN, y + 12.0, right - lw - 16.0 - x - IN, INK);
                        words(&self.k.f, cv, &tapes::tape_of(t), x + IN, y + 32.0, right - lw - 16.0 - x - IN, soft(fill));
                    } else {
                        words(&self.k.f, cv, &t.title, x + IN, y + 22.0, right - lw - 16.0 - x - IN, INK);
                    }
                    self.k.f.label_end(cv, body(), &length, right, y + 22.0, soft(fill));
                }
                _ => {}
            }
        }
        cv.set_shift_y(shift);
        Self::s_fade(cv, bottom);
        cv.set_clip(clip);
        self.s_round(cv, "chevron-left", Hit::Back);
    }

    /// The player (`.mxp`): close, where it plays from, the grille, the title, the tape line,
    /// three round keys, the volume.
    fn s_player(&mut self, cv: &mut Canvas, s: &Scene) {
        let d = deck();
        self.s_round(cv, "chevron-down", Hit::Close);
        let Some(t) = s.current else { return };
        let f = &self.k.f;
        let style = body();
        f.label_mid(cv, style, "Playing from", 0.0, 360.0, 46.0, soft(st::GROUND));
        f.label_mid(cv, style, &f.fit(style, &tapes::tape_of(t), 220.0), 0.0, 360.0, 66.0, INK);
        // (9 Dec, faceplate 8157a77) the round heart key at the top right: an outline, filled once
        // the title is kept
        let held = self.pressed == Some(Hit::PlayerHeart);
        st::round_key(cv, 360.0 - 12.0 - 44.0, 44.0, held);
        let ground = if held { PRESSED } else { TILE };
        let _ = ground;
        heart(cv, 360.0 - 12.0 - 22.0 - 10.0, 56.0, 20.0, t.favorite.then_some(INK), Some((INK, 1.6)));
        self.s_face(cv, s, t);
        self.s_title(cv, t);
        self.s_line(cv, s, t);
        let keys = d.keys;
        let round = |cv: &mut Canvas, cx: f32, r: f32, fill: Color, glyph: &str, ink: Color| {
            cv.circle(cx * SCALE, (keys + 42.0) * SCALE, r * SCALE, fill);
            fp::icon(cv, glyph, cx - 12.0, keys + 30.0, 24.0, ink);
        };
        let (pp, pl, nx) = (self.pressed == Some(Hit::Prev), self.pressed == Some(Hit::Play), self.pressed == Some(Hit::Next));
        round(cv, 78.0, 32.0, if pp { PRESSED } else { TILE }, "prev", INK);
        round(cv, 180.0, 42.0, if pl { KEY_PRESSED } else { KEY }, if s.playing { "pause" } else { "play" }, ON_KEY);
        round(cv, 282.0, 32.0, if nx { PRESSED } else { TILE }, "next", INK);
        self.s_volume(cv, s);
    }

    /// The grille, carried by the finger or standing still.
    fn s_face(&mut self, cv: &mut Canvas, s: &Scene, t: &Track) {
        let (x, y, side) = deck().grille;
        let carried = self.swing.value;
        let ink = mix(st::GROUND, INK, 1.0 - (carried.abs() / 320.0).min(1.0) * 0.7);
        self.grille(cv, t, s, x + carried, y, side, super::HOLES, ink);
        let on = s.playing && s.current.is_some_and(|c| c.id == t.id);
        self.st.easing = !on && self.patterns.iter().any(|p| p.track == t.id && p.n == super::HOLES && p.live > 0.002);
    }

    /// The tape put where the finger asks (shown at once: the player takes it a moment later).
    pub(super) fn s_asked(&mut self, ms: u64) {
        self.st.asked = Some((ms, violet::frame::time()));
    }

    /// Where the tape is shown to be: where a finger put it, for a moment, else the player's.
    fn s_pos(&self, s: &Scene) -> u64 {
        match self.st.asked {
            Some((ms, at)) if self.down.is_some() || violet::frame::time().saturating_duration_since(at) < Duration::from_millis(300) => ms,
            _ => s.pos_ms,
        }
    }

    fn s_title(&self, cv: &mut Canvas, t: &Track) {
        let (f, d) = (&self.k.f, deck());
        let title = fp::t().title;
        f.label_mid(cv, title, &f.fit(title, &t.title, 328.0), 0.0, 360.0, d.title, INK);
        f.label_mid(cv, body(), &f.fit(body(), &tapes::tape_of(t), 328.0), 0.0, 360.0, d.title + 22.0, soft(st::GROUND));
    }

    /// The tape line: a bar 6 high (12 held), black as far as the tape has played, a knob of 22
    /// under the finger while it is held, the time played (black while held) and the length.
    fn s_line(&self, cv: &mut Canvas, s: &Scene, t: &Track) {
        let d = deck();
        let held = self.st.held.value(violet::frame::time());
        let h = line::REST + (line::HELD - line::REST) * held;
        let mid = d.line + line::KNOB / 2.0;
        let y = mid - h / 2.0;
        // (whole device pixels: the bar's edges do not shimmer as it grows)
        let (y, h) = (fp::snap(y), fp::snap(h));
        cv.round_rect(st::rect(LINE_X, y, LINE_W, h), 6.0f32.min(h / 2.0) * SCALE, TILE);
        let pos = self.s_pos(s);
        let share = if t.duration_ms > 0 { (pos as f32 / t.duration_ms as f32).clamp(0.0, 1.0) } else { 0.0 };
        let w = LINE_W * share;
        if w > 0.0 {
            // the bar rounds the fill's left end (its overflow is hidden); the fill's own corner is 3
            let r = (h / 2.0).min(w / 2.0);
            cv.round_rect(st::rect(LINE_X, y, w.max(2.0 * r), h), r * SCALE, INK);
            if w > h / 2.0 + 3.0 {
                cv.round_rect(st::rect(LINE_X + h / 2.0, y, w - h / 2.0, h), 3.0f32.min(h / 2.0) * SCALE, INK);
            }
        }
        if held > 0.0 {
            cv.circle((LINE_X + w) * SCALE, mid * SCALE, line::KNOB / 2.0 * held * SCALE, INK);
        }
        let times = d.line + line::KNOB + 8.0;
        tabular(&self.k.f, cv, &time(pos), LINE_X, times, mix(soft(st::GROUND), INK, held));
        let length = time(t.duration_ms);
        tabular(&self.k.f, cv, &length, LINE_X + LINE_W - tabular_width(&self.k.f, &length), times, soft(st::GROUND));
    }

    /// The volume, a key of the page (`fp-slider` md in Studio): 63 high, corner 19, the level a
    /// darker grey as far as it goes, the figure in the thin face (26/30) 28 in, its unit after
    /// it, the speaker 24 in from the right.
    fn s_volume(&self, cv: &mut Canvas, s: &Scene) {
        let d = deck();
        let (x, w) = (SIDE, 360.0 - 2.0 * SIDE);
        let bar = st::rect(x, d.volume, w, KEY_H);
        cv.round_rect(bar, KEY_RADIUS * SCALE, TILE);
        let share = s.volume.min(15) as f32 / 15.0;
        let clip = cv.clip();
        cv.set_clip(clip.intersect(fp::bounds(x, d.volume, w * share, KEY_H)));
        cv.round_rect(bar, KEY_RADIUS * SCALE, LEVEL);
        cv.set_clip(clip);
        // the figure in steps of 5 (the slider's step)
        let figure = format!("{}", ((share * 20.0).round() * 5.0) as u32);
        let big = Style { mono: false, size: 26.0, line: 30.0, weight: 300, tracking_em: 0.0, uppercase: false };
        let unit = Style { mono: false, size: 11.0, line: 14.0, weight: 500, tracking_em: 0.005, uppercase: false };
        let f = &self.k.f;
        let top = d.volume + ((KEY_H - big.line) / 2.0).round();
        f.label(cv, big, &figure, x + 28.0, top, INK);
        let baseline = self.k.baseline(big);
        f.label(cv, unit, "%", x + 28.0 + f.width(big, &figure) + 2.0, top + baseline - self.k.baseline(unit), INK);
        fp::icon(cv, "volume", x + w - 24.0 - 24.0, d.volume + (KEY_H - 24.0) / 2.0, 24.0, INK);
    }

    /// While a track plays, only what moves is drawn again: the grille, the time, the line.
    pub(super) fn s_playback_frame(&mut self, cv: &mut Canvas, s: &Scene, screen: &mut violet::Screen) {
        let Some(t) = s.current else { return };
        let d = deck();
        let band = fp::bounds(0.0, d.face.0, 360.0, d.keys - 4.0 - d.face.0);
        let clip = cv.clip();
        cv.set_clip(clip.intersect(band));
        cv.fill(band, st::GROUND);
        self.s_face(cv, s, t);
        self.s_title(cv, t);
        self.s_line(cv, s, t);
        cv.set_clip(clip);
        screen.show(cv, Rect::new(0, band.y0, cv.w as i32, band.y1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{library::Track, player::BANDS};
    use super::super::Action;
    use violet::{
        device::{TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP},
        faceplate::look::{settings_from, wear},
    };

    fn library() -> Vec<Track> {
        let (mut tracks, mut local) = (Vec::new(), Default::default());
        crate::synth::include(&mut tracks, &mut local);
        tracks
    }

    fn scene<'a>(view: &'a View, tracks: &'a [Track], filtered: &'a [usize], current: Option<&'a Track>) -> Scene<'a> {
        static OFFLINE: crate::sync::LinkMode = crate::sync::LinkMode::Offline;
        static EMPTY: std::sync::OnceLock<std::collections::HashSet<String>> = std::sync::OnceLock::new();
        Scene {
            view,
            tracks,
            filtered,
            local_ids: EMPTY.get_or_init(Default::default),
            current,
            downloading_id: None,
            playing: false,
            pos_ms: 0,
            bands: [0.; BANDS],
            level: 0.,
            volume: 12,
            link: &OFFLINE,
            sync_msg: "",
            mac_status: "",
            gen_mode: 0,
            gen_station: 10,
            gen_length: 0,
            gen_count: 5,
            gen_picker: None,
        }
    }

    fn studio() -> std::sync::MutexGuard<'static, ()> {
        let look = crate::kit::tests::wearing();
        wear(settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio"), ("seam", "4")]));
        look
    }

    fn tap(face: &mut Music, s: &Scene, x: f32, y: f32) -> Vec<Action> {
        face.touch(TOUCH_DOWN, (2. * x) as i32, (2. * y) as i32, s);
        face.touch(TOUCH_UP, (2. * x) as i32, (2. * y) as i32, s)
    }

    /// owner-music, -open, -end, -search, -favs, owner-music-tapes, -tape, -mini, -player (9 Dec,
    /// faceplate 8157a77 and aa0385b): what a touch asks for where.
    #[test]
    fn a_touch_on_studio_asks_for_what_is_under_it() {
        let _look = studio();
        let mut tracks = library();
        crate::library::seed_favourites_into(&mut tracks);
        let mut face = Music::new();
        let first = View::Stations;
        let s = scene(&first, &tracks, &[], None);
        // Favourites at 312, its heart key 18 from its end; the first genre's pill at 454
        assert_eq!(tap(&mut face, &s, 100., 355.), [Action::OpenFavorites]);
        assert_eq!(tap(&mut face, &s, 308., 355.), [Action::PlayFavourites]);
        assert!(tap(&mut face, &s, 180., 497.).is_empty(), "a pill opens in place");
        assert_eq!(face.st.open, Some(0));
        std::thread::sleep(Duration::from_millis(400));
        // open (owner-music-open): its tapes 60 high from 540, then the agent's row
        assert_eq!(tap(&mut face, &s, 180., 570.), [Action::OpenTape("Future French House".into(), "2 December".into())]);
        assert_eq!(tap(&mut face, &s, 180., 630.), [Action::OpenTape("Future French House".into(), "30 November".into())]);
        assert_eq!(tap(&mut face, &s, 180., 690.), [Action::Ask("Make me a mixtape of Future French House".into())]);
        assert!(tap(&mut face, &s, 180., 497.).is_empty());
        assert_eq!(face.st.open, None, "touched again it shuts");
        std::thread::sleep(Duration::from_millis(400));
        // the end of the page (owner-music-end): Make a mixtape 20 under the last pill, 24 over the end
        assert_eq!(face.s_most_scroll(&s), 454. + 18. * 90. + 20. + 63. + 24. - 728.);
        face.scroll.set(face.s_most_scroll(&s));
        assert_eq!(tap(&mut face, &s, 180., 670.), [Action::Ask("Make me a new mixtape".into())]);
        // Tapes, at the foot: its rows from 106, 90 apart
        assert!(tap(&mut face, &s, 264., 760.).is_empty());
        assert_eq!((face.st.place, face.scroll.offset()), (1, 0.));
        assert_eq!(tap(&mut face, &s, 180., 137.), [Action::OpenTape("Future French House".into(), "2 December".into())]);
        assert_eq!(tap(&mut face, &s, 180., 227.), [Action::OpenTape("Future French House".into(), "30 November".into())]);
        // with something playing the mini player stands over the places (664, 12 in), the list ends
        // at its top
        let s = scene(&first, &tracks, &[], Some(&tracks[0]));
        assert_eq!(face.s_window(&s), (0., 664.));
        assert_eq!(tap(&mut face, &s, 100., 696.), [Action::OpenPlayer]);
        assert_eq!(tap(&mut face, &s, 316., 696.), [Action::Toggle]);
        // a tape: Play at 320, its tracks from 407, 68 apart
        let tape = View::Playlist(PlaylistKind::Tape("Lo-Fi Hip-Hop".into(), "Field tape".into()));
        let s = scene(&tape, &tracks, &[0, 1, 2, 3], None);
        face.enter();
        assert_eq!(tap(&mut face, &s, 180., 351.), [Action::PlayRow(0)]);
        assert_eq!(tap(&mut face, &s, 180., 507.), [Action::PlayRow(1)]);
        assert_eq!(tap(&mut face, &s, 34., 66.), [Action::Back]);
        // Favourites' page (owner-music-favs): Play at 300, the favourites from 387, 68 apart
        let favs = View::Playlist(PlaylistKind::Favorites);
        let kept = crate::tapes::favorite_indices(&tracks);
        let s = scene(&favs, &tracks, &kept, None);
        assert_eq!(tap(&mut face, &s, 180., 331.), [Action::PlayRow(0)]);
        assert_eq!(tap(&mut face, &s, 180., 487.), [Action::PlayRow(1)]);
        // the player: close, its heart, the three keys
        let player = View::NowPlaying;
        let s = scene(&player, &tracks, &[0, 1, 2, 3], Some(&tracks[1]));
        assert_eq!(tap(&mut face, &s, 34., 66.), [Action::ClosePlayer]);
        assert_eq!(tap(&mut face, &s, 326., 66.), [Action::ToggleCurrentFavorite]);
        assert_eq!(tap(&mut face, &s, 78., 663.), [Action::Step(-1)]);
        assert_eq!(tap(&mut face, &s, 180., 663.), [Action::Toggle]);
        assert_eq!(tap(&mut face, &s, 282., 663.), [Action::Step(1)]);
        // the volume, the player's foot from 12 to 348
        assert_eq!(face.touch(TOUCH_DOWN, 2 * 344, 2 * 756, &s), [Action::Volume(15)]);
        face.touch(TOUCH_UP, 2 * 344, 2 * 756, &s);
    }

    /// (9 Dec, the iOS audit) Genres · Tapes changed back while its white tile slides: the tile
    /// turns from where it is with the speed it had, on `move`, instead of stopping dead.
    #[test]
    fn the_places_tile_keeps_its_speed_when_turned_mid_slide() {
        let _look = studio();
        let tracks = library();
        let mut face = Music::new();
        let first = View::Stations;
        let s = scene(&first, &tracks, &[], None);
        assert!(tap(&mut face, &s, 264., 760.).is_empty());
        assert_eq!(face.st.place, 1);
        std::thread::sleep(Duration::from_millis(60));
        face.st.thumb.advance(violet::frame::time(), &spring::MOVE, 0.002);
        let (at, speed) = (face.st.thumb.value, face.st.thumb.velocity);
        assert!(at > 0.05 && at < 0.95 && speed > 1.0, "on its way to Tapes: {at} {speed}");
        // Genres again, mid-slide
        assert!(tap(&mut face, &s, 96., 760.).is_empty());
        assert_eq!((face.st.place, face.st.thumb.target), (0, 0.0));
        assert!(face.st.thumb.velocity > 0.5 * speed, "it keeps going for a moment: {} of {speed}", face.st.thumb.velocity);
        std::thread::sleep(Duration::from_millis(15));
        face.st.thumb.advance(violet::frame::time(), &spring::MOVE, 0.002);
        assert!(face.st.thumb.value >= at - 0.01, "no dead stop: {} from {at}", face.st.thumb.value);
        std::thread::sleep(Duration::from_millis(700));
        face.st.thumb.advance(violet::frame::time(), &spring::MOVE, 0.002);
        assert!(face.st.thumb.value.abs() < 0.01, "home at Genres");
    }

    /// owner-music-search: a touch on the field brings the keyboard; what is typed lists the titles
    /// whose name, tape or genre has it ("2 found" for "rain"), as rows from 344; a row plays it.
    #[test]
    fn studio_s_search_lists_the_titles_it_finds() {
        let _look = studio();
        let tracks = library();
        let mut face = Music::new();
        let first = View::Stations;
        let s = scene(&first, &tracks, &[], None);
        assert!(tap(&mut face, &s, 180., 270.).is_empty());
        assert!(face.typing, "the field has the caret");
        face.search = "rain".into();
        let found: Vec<&str> = face.s_found(&s).iter().map(|&i| tracks[i].title.as_str()).collect();
        assert_eq!(found, ["Rain check", "First train"]);
        let rain = tracks.iter().find(|t| t.title == "Rain check").unwrap().id.clone();
        face.set_typing(false);
        assert_eq!(tap(&mut face, &s, 180., 375.), [Action::PlayTrack(rain)]);
    }

    /// owner-music: the number of titles and of tapes, and Favourites as the design's first start
    /// has it (every thirteenth title from the fifth: twelve, 24 minutes).
    #[test]
    fn studio_s_first_page_counts_what_the_design_counts() {
        let mut tracks = library();
        assert_eq!((tracks.len(), crate::tapes::tapes(&tracks).len(), crate::tapes::genres(&tracks).len()), (153, 31, 18));
        crate::library::seed_favourites_into(&mut tracks);
        let kept = crate::tapes::favorite_indices(&tracks);
        let ms: u64 = kept.iter().map(|&i| tracks[i].duration_ms).sum();
        assert_eq!((kept.len(), mins(ms)), (12, 24));
        assert_eq!(tracks[kept[0]].title, "Rain check");
    }

    /// A pill opens over 380 ms on the settling curve, and the page under it moves with it.
    #[test]
    fn a_pill_opens_in_place_over_380_ms() {
        let _look = studio();
        let tracks = library();
        let mut face = Music::new();
        let first = View::Stations;
        let s = scene(&first, &tracks, &[], None);
        let tall = face.s_page(&s).height;
        let at = violet::frame::time();
        face.st.toggle(1, at);
        assert!(face.animating(), "it moves");
        let half = face.st.fold(1, at + Duration::from_millis(95));
        assert!(half > 0.5 && half < 1.0, "quick at first: {half}");
        assert_eq!(face.st.fold(1, at + Duration::from_millis(400)), 1.0);
        std::thread::sleep(Duration::from_millis(400));
        assert!(!face.animating());
        // Latin House: two tapes and its agent's row, 8 under them
        assert_eq!(face.s_page(&s).height, tall + 3. * 60. + 8.);
    }

    /// The tape line (the owner: "make the thing to scrub through the timeline more
    /// interactive"): a touch puts the tape where the finger is, felt; held, the line thickens
    /// and its knob comes up; dragged, the tape follows the finger with a tick a second; let go,
    /// it settles back in 220 ms.
    #[test]
    fn the_tape_line_answers_the_finger() {
        use violet::faceplate::feel;
        let _look = studio();
        let tracks = library();
        let mut face = Music::new();
        let player = View::NowPlaying;
        let t = &tracks[1];
        let s = scene(&player, &tracks, &[0, 1, 2, 3], Some(t));
        feel::record(true);
        feel::take();
        // a third along the line (32 + 296 / 3)
        let x = LINE_X + LINE_W / 3.;
        let asked = face.touch(TOUCH_DOWN, (2. * x) as i32, 2 * 550, &s);
        let at = t.duration_ms / 3;
        assert!(matches!(asked[..], [Action::Seek(ms)] if ms.abs_diff(at) < 400), "{asked:?} {at}");
        assert_eq!(feel::take(), ["tick"]);
        assert!(face.animating(), "the line thickens");
        // 8 px on is 8 / 296 of the track: a tick a second it passes
        let Action::Seek(from) = asked[0] else { unreachable!() };
        let asked = face.touch(TOUCH_MOVE, (2. * (x + 8.)) as i32, 2 * 550, &s);
        let want = from + (8. / LINE_W * t.duration_ms as f32) as u64;
        assert!(matches!(asked[..], [Action::Seek(ms)] if ms.abs_diff(want) < 50), "{asked:?} {want}");
        assert!(!feel::take().is_empty(), "seconds passed under the finger");
        std::thread::sleep(Duration::from_millis(260));
        assert!((face.st.held.value(violet::frame::time()) - 1.).abs() < 1e-3, "held: 12 high, the knob up");
        face.touch(TOUCH_UP, (2. * (x + 8.)) as i32, 2 * 550, &s);
        assert!(face.st.held.moving(violet::frame::time()));
        std::thread::sleep(Duration::from_millis(260));
        assert!(face.st.held.value(violet::frame::time()).abs() < 1e-3 && !face.animating(), "settled back");
        feel::record(false);
    }

    /// The places slide; a place chosen again is nothing; a page drawn moves nothing by itself
    /// but its drawings' boil and its ring, which ask for a frame of their own a few times a second.
    #[test]
    fn the_genres_boil_and_nothing_else_moves() {
        let _look = studio();
        let tracks = library();
        let mut face = Music::new();
        let first = View::Stations;
        let s = scene(&first, &tracks, &[], None);
        let mut cv = Canvas::new(violet::W, violet::H);
        face.draw(&mut cv, &s);
        // (the pills' sketches boil; Make a mixtape's ring is out of sight, under the fold)
        assert!(face.st.boiling && !face.st.ringing && !face.animating());
        assert!(face.s_wait().is_some_and(|w| w <= Duration::from_millis(125)));
        tap(&mut face, &s, 264., 760.);
        assert!(face.animating(), "the white tile slides to Tapes");
        face.draw(&mut cv, &s);
        assert!(!face.st.boiling, "Tapes has no drawings");
    }

    #[test]
    fn the_player_stands_where_the_reference_has_it() {
        let d = deck();
        // owner-music-player (9 Dec: the volume 12 over the foot): the grille 309.11 at (25.44,
        // 133.94); the title at 489, the line's track at 551, the keys at 621, the volume at 725
        assert!((d.grille.2 - 309.12).abs() < 0.01 && (d.grille.0 - 25.44).abs() < 0.01 && (d.grille.1 - 133.94).abs() < 0.01, "{:?}", d.grille);
        assert_eq!((d.title, d.line, d.keys, d.volume), (489.0, 551.0, 621.0, 725.0));
    }

    #[test]
    fn the_line_settles_on_its_curve() {
        assert!(settle_curve(0.0).abs() < 1e-3 && (settle_curve(1.0) - 1.0).abs() < 1e-3);
        assert!(settle_curve(0.3) > 0.8, "quick at first: {}", settle_curve(0.3));
    }
}
