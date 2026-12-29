//! Music in the phone's own look (Studio). Every page is made of the parts all applications have (violet::faceplate::kit; the distances: faceplate/studio.rs):
//!
//! - **The first page**: Music, the number of titles as its figure, a field to search in; Favourites, then the genres, each a row with its instrument drawn by hand (sketch.rs). A search
//!   lists the titles found.
//! - **Tapes** beside it: every tape as a row, its sound's picture at the right; a field of its own. The two stand side by side, and a finger that goes sideways carries both and the white
//!   of the bar at the foot (interactions.musicPlaces); each keeps its scroll and its words.
//! - **What plays** rides over the bar as a tile with one black key.
//! - **A page over them** (a genre, a tape, Favourites): its picture beside the way back, its name under it, Play, then its titles; a genre's under the names of their tapes.
//! - **The player**: the grille, the title, a line to wind along, three round keys, and the volume as in the control center: a line with weight (faceplate/slider.rs).
//!
//! The drawings move as every sign of the phone does (shop/parts.rs `boils`): six times a second, for two seconds after they come, and then rest. (They went on for ever, and every row of
//! them was drawn again eight times a second for as long as Music was open.)
//!
//! Everything here is drawn when the Studio design is in use; Music's own look stays as it was.
use super::{sketch, time, Drag, Hit, Music, Scene};
use crate::{library::Track, tapes, ui::PlaylistKind, ui::View};
use std::time::{Duration, Instant};
use violet::keyboard;
use violet::{
    faceplate::{
        self as fp,
        interactions::haptics::scrub_line as line, kit,
        slider::{self, Slider},
        spring::Motion,
        studio::{self as st, COLUMN, EDGE, INK, KEY, KEY_H, KEY_PRESSED, ON_KEY, PRESSED, ROW_H, TILE},
        tokens::{gesture, spring},
        touch::Pressed,
        Style, SCALE,
    },
    mix,
    shop::parts::{self as p, Look, Says, SOFT, SOFT_TILE},
    Canvas, Color, Rect,
};

/// The places at the foot.
pub const PLACES: [&str; 2] = ["Genres", "Tapes"];
/// The row of the tape that plays (`.mx-row.is-now`).
const NOW: Color = 0xFFE4E4E4;
/// The places: 56 high, 12 over the screen's foot; the mini player 64 over them, 4 apart; both 12 from the glass.
const PLACES_Y: f32 = 800.0 - st::FOOT_BOTTOM - st::PLACES_H;
const SIDE: f32 = st::FOOT_SIDE;
const MINI_H: f32 = 64.0;
const MINI_Y: f32 = PLACES_Y - st::GAP - MINI_H;
/// The agent's ring in a dark key: how often it is drawn again.
const RING_FPS: f32 = 30.0;
/// The tape line is as wide as the lines of a page.
const LINE_X: f32 = COLUMN;
const LINE_W: f32 = kit::LINE_END - COLUMN;
/// The length of the line a finger winds along.
pub const LINE_SPAN: f32 = LINE_W;

/// The first page: its figure, the field, and what follows that.
const FIELD_TOP: f32 = st::FIGURE_END;
const HEAD_END: f32 = FIELD_TOP + st::SEARCH_H + st::UNDER;
/// The name of a group right under a field stands farther from it than from its own rows.
const FOUND_NAME: f32 = FIELD_TOP + st::SEARCH_H + 2.0 * st::UNDER;
/// Tapes: its field under its name, the tapes under that.
const TAPES_FIELD: f32 = st::BELOW;
const TAPES_ROWS: f32 = TAPES_FIELD + st::SEARCH_H + st::UNDER;
/// A row's drawing, whose lines end where words end (its box has 6 round them), and a tape's picture.
const SKETCH: f32 = 56.0;
const SKETCH_X: f32 = kit::LINE_END + 6.0 - SKETCH;
const SKETCH_IN: f32 = (ROW_H - SKETCH) / 2.0;
const PICTURE_W: f32 = 44.0;
const PICTURE_X: f32 = kit::RIGHT - st::END - PICTURE_W;
/// A page about one thing: its picture as high as the head begins, its name 12 under it, a line right under that; what one can do `APART` further.
const HEADS: f32 = 112.0;
const HEADS_TOP: f32 = st::HEAD_TOP;
const HEADS_NAME: f32 = HEADS_TOP + HEADS + st::UNDER;
const HEADS_LINE: f32 = HEADS_NAME + 22.0;
const HEADS_END: f32 = HEADS_LINE + 20.0 + st::APART;
/// What a page leaves under its last row.
const PAGE_FOOT: f32 = 24.0;

/// (9 Dec, faceplate interactions.musicPlaces) the places carried sideways: let go past `COMMIT`
/// of the way, or thrown faster than `FLING` px a second, the next place; past the first or the
/// last the pages give as rubber, `RUBBER` of the screen's width at most.
const COMMIT: f32 = 0.5;
const FLING: f32 = 300.0;
const RUBBER: f32 = 0.18;

/// The volume, 56 high for a finger: its sign on the column of the words, a line, and its figure where words end.
const VOLUME_H: f32 = 56.0;
const VOLUME_X: f32 = COLUMN + 20.0 + 14.0;
/// (its figure has as much room as in the control center: the line gets longer toward it when it is pulled there)
const VOLUME_W: f32 = kit::LINE_END - 44.0 - VOLUME_X;

/// What the sound plays on, a pill under what is said at the player's head: as far from those words as the round keys are from the glass, and its sign.
const OUTPUT_Y: f32 = 100.0;
const OUTPUT_H: f32 = 40.0;
const OUTPUT_SIGN: f32 = 20.0;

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

/// `output`: what the sound plays on is said there, and the face begins under that.
fn deck(output: bool) -> Deck {
    let volume = 800.0 - st::FOOT_BOTTOM - VOLUME_H;
    let keys = volume - 20.0 - 84.0;
    let line = keys - 20.0 - 50.0;
    let title = line - 20.0 - 42.0;
    let face = (if output { OUTPUT_Y + OUTPUT_H + 4.0 } else { st::HEAD_END }, title);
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
    /// (9 Dec, item 42) the place not in view keeps its own words and scroll: what is in view has
    /// Music's `search` and `scroll`, and they change places when the place does.
    pub other_search: String,
    pub other_scroll: f32,
    /// How far the page being drawn stands to the side (logical px; the places side by side).
    ox: f32,
    /// The volume, and when it moved on last.
    pub volume: Slider,
    stepped: Option<Instant>,
    /// When the page in view came: its drawings move for a while from then on.
    pub came: Instant,
}

impl Default for State {
    fn default() -> Self {
        Self {
            place: 0,
            thumb: Motion::at(0.0),
            held: Settle::default(),
            boiling: false,
            ringing: false,
            drawn: (0, 0),
            due: false,
            easing: false,
            asked: None,
            shown: None,
            shown_playing: false,
            other_search: String::new(),
            other_scroll: 0.0,
            ox: 0.0,
            volume: Slider::new(slider::LINE, VOLUME_W, slider::STEPS, 0.0),
            stepped: None,
            came: Instant::now(),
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
    /// A search field (the first page's, Tapes'), and the key in it that clears it; Favourites; a
    /// genre (its place in `tapes::genres`); a title the search found (its place in the library)
    Field,
    Clear,
    Favs,
    Genre(usize),
    Found(usize),
}

/// A page: what is on it, where (x, y from the top of what scrolls, w, h), how tall it is, and
/// the words that stand on it between its rows (a genre's tapes: y, the name, its count).
struct Page {
    spots: Vec<(Spot, f32, f32, f32, f32)>,
    height: f32,
    labels: Vec<(f32, String, String)>,
}

/// "1 tape", "2 tapes".
fn many(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

fn mins(ms: u64) -> u64 {
    (ms as f64 / 60_000.0).round() as u64
}

fn summary(t: &tapes::Tape) -> String {
    format!("{}, {}, {} min", t.genre, many(t.tracks.len(), "title"), mins(t.length_ms()))
}

fn body() -> Style {
    p::body()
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
            View::Playlist(_) => (0.0, 800.0),
            View::NowPlaying => (st::HEAD_END, st::HEAD_END),
            // (the search field's keyboard, while it is up, takes the foot)
            _ => (0.0, Self::s_foot(s).min(800.0 - keyboard::HEIGHT * self.up() - 8.0)),
        }
    }

    /// What the page in view holds, from the top of what scrolls.
    fn s_page(&self, s: &Scene) -> Page {
        self.s_page_of(s, self.st.place, &self.search)
    }

    /// What a page holds, from the top of what scrolls: a page over the places, or (on the root)
    /// the place `place` with `search` in its field.
    fn s_page_of(&self, s: &Scene, place: usize, search: &str) -> Page {
        let mut spots = Vec::new();
        let mut labels = Vec::new();
        let height;
        match s.view {
            View::Playlist(PlaylistKind::Genre(g)) => {
                // Play, then the titles under the name of their tape, and the agent's key
                if !s.filtered.is_empty() {
                    spots.push((Spot::PlayAll, EDGE, HEADS_END, kit::W, KEY_H));
                }
                let mut y = HEADS_END + KEY_H + st::APART;
                let all = tapes::tapes(s.tracks);
                let mine: Vec<&tapes::Tape> = all.iter().filter(|t| t.genre == g.as_str()).collect();
                for t in &mine {
                    labels.push((y, t.name.clone(), many(t.tracks.len(), "title")));
                    y += kit::UNDER_NAME;
                    for k in &t.tracks {
                        if let Some(row) = s.filtered.iter().position(|&i| s.tracks[i].id == k.id) {
                            spots.push((Spot::Track(row), EDGE, y, kit::W, st::LINE_H));
                            y += st::LINE_H + st::gap();
                        }
                    }
                    y += st::APART - st::gap();
                }
                // (none: the line that says so stands where Play would)
                let key = if mine.is_empty() { HEADS_END + 40.0 + st::APART } else { y };
                spots.push((Spot::Make, EDGE, key, kit::W, KEY_H));
                height = key + KEY_H + PAGE_FOOT;
            }
            View::Playlist(kind) => {
                // (Favourites: each title over its tape; nothing kept yet: the line that says how, where Play would stand)
                let favs = matches!(kind, PlaylistKind::Favorites);
                let row = if favs { ROW_H } else { st::LINE_H };
                if !(favs && s.filtered.is_empty()) {
                    spots.push((Spot::PlayAll, EDGE, HEADS_END, kit::W, KEY_H));
                }
                let first = HEADS_END + KEY_H + st::UNDER;
                for n in 0..s.filtered.len() {
                    spots.push((Spot::Track(n), EDGE, first + n as f32 * (row + st::gap()), kit::W, row));
                }
                height = first + s.filtered.len() as f32 * (row + st::gap()) - st::gap() + PAGE_FOOT;
            }
            _ if place == 1 => {
                // Tapes: its field, then every tape whose name, genre or a title has the words
                if !search.trim().is_empty() {
                    spots.push((Spot::Clear, kit::RIGHT - st::SEARCH_H, TAPES_FIELD, st::SEARCH_H, st::SEARCH_H));
                }
                spots.push((Spot::Field, EDGE, TAPES_FIELD, kit::W, st::SEARCH_H));
                let shown = Self::s_tapes_found(s, search);
                for (n, &i) in shown.iter().enumerate() {
                    spots.push((Spot::Tape(i), EDGE, TAPES_ROWS + n as f32 * (ROW_H + st::gap()), kit::W, ROW_H));
                }
                height = TAPES_ROWS + if shown.is_empty() { 60.0 } else { shown.len() as f32 * (ROW_H + st::gap()) - st::gap() } + PAGE_FOOT;
            }
            _ => return self.s_first(s, search),
        }
        Page { spots, height, labels }
    }

    /// The tapes Tapes shows for `search` (as places in `tapes::tapes`): all of them, or those
    /// whose name, genre or one of whose titles has the words.
    fn s_tapes_found(s: &Scene, search: &str) -> Vec<usize> {
        let q = search.trim().to_lowercase();
        let has = |v: &str| v.to_lowercase().contains(&q);
        tapes::tapes(s.tracks).iter().enumerate().filter(|(_, t)| q.is_empty() || has(&t.name) || has(t.genre) || t.tracks.iter().any(|k| has(&k.title))).map(|(i, _)| i).collect()
    }

    /// The titles the search finds (a title, its tape or its genre has the words), at most 40
    /// (music.js `hits.slice(0, 40)`), as places in the library.
    fn s_found(s: &Scene, search: &str) -> Vec<usize> {
        let q = search.trim().to_lowercase();
        if q.is_empty() {
            return Vec::new();
        }
        let has = |v: &str| v.to_lowercase().contains(&q);
        (0..s.tracks.len()).filter(|&i| has(&s.tracks[i].title) || has(&tapes::tape_of(&s.tracks[i])) || has(tapes::genre_of(&s.tracks[i]))).take(40).collect()
    }

    /// The first page: its head, then either what the search finds or Favourites, the genres (a row each) and Make a mixtape.
    fn s_first(&self, s: &Scene, search: &str) -> Page {
        let (mut spots, mut labels) = (Vec::new(), Vec::new());
        if !search.trim().is_empty() {
            spots.push((Spot::Clear, kit::RIGHT - st::SEARCH_H, FIELD_TOP, st::SEARCH_H, st::SEARCH_H));
        }
        spots.push((Spot::Field, EDGE, FIELD_TOP, kit::W, st::SEARCH_H));
        if !search.trim().is_empty() {
            // how many were found, then the titles, each over its tape
            let found = Self::s_found(s, search);
            if found.is_empty() {
                return Page { spots, height: HEAD_END + 60.0 + PAGE_FOOT, labels };
            }
            labels.push((FOUND_NAME, many(found.len(), "title"), String::new()));
            let mut y = FOUND_NAME + kit::UNDER_NAME;
            for &i in &found {
                spots.push((Spot::Found(i), EDGE, y, kit::W, ROW_H));
                y += ROW_H + st::gap();
            }
            return Page { spots, height: y - st::gap() + PAGE_FOOT, labels };
        }
        spots.push((Spot::Favs, EDGE, HEAD_END, kit::W, ROW_H));
        let genres = tapes::genres(s.tracks).len();
        let mut y = HEAD_END + ROW_H + st::APART;
        labels.push((y, "Genres".into(), genres.to_string()));
        y += kit::UNDER_NAME;
        for g in 0..genres {
            spots.push((Spot::Genre(g), EDGE, y, kit::W, ROW_H));
            y += ROW_H + st::gap();
        }
        let key = y - st::gap() + st::APART;
        spots.push((Spot::Make, EDGE, key, kit::W, KEY_H));
        Page { spots, height: key + KEY_H + PAGE_FOOT, labels }
    }

    pub(super) fn s_most_scroll(&self, s: &Scene) -> f32 {
        let (top, bottom) = self.s_window(s);
        if *s.view == View::NowPlaying {
            return 0.0;
        }
        (self.s_page(s).height - (bottom - top)).max(0.0)
    }

    pub(super) fn s_hit(&self, s: &Scene, x: f32, y: f32) -> Option<Hit> {
        if *s.view == View::NowPlaying {
            let d = deck(s.output.is_some());
            if kit::head_hit(kit::KEY_LEFT, x, y) {
                return Some(Hit::Close);
            }
            if let Some([ox, oy, w, h]) = s.output.map(|name| self.s_output_at(name)) {
                if (ox - 12.0..ox + w + 12.0).contains(&x) && (oy - 6.0..oy + h + 4.0).contains(&y) {
                    return Some(Hit::Output);
                }
            }
            // (9 Dec) the heart at the top right keeps the title
            if kit::head_hit(kit::KEY_RIGHT, x, y) && s.current.is_some() {
                return Some(Hit::PlayerHeart);
            }
            if (d.keys - 4.0..d.keys + 88.0).contains(&y) {
                return Some(if x < 129.0 { Hit::Prev } else if x >= 231.0 { Hit::Next } else { Hit::Play });
            }
            return None;
        }
        let page = matches!(s.view, View::Playlist(_));
        if page && kit::head_hit(kit::KEY_LEFT, x, y) {
            return Some(Hit::Back);
        }
        if !(EDGE..360.0 - EDGE).contains(&x) {
            return None;
        }
        if !page {
            if (PLACES_Y..PLACES_Y + st::PLACES_H).contains(&y) {
                return Some(Hit::Place(st::place_at(x, PLACES.len())));
            }
            if s.current.is_some() && (MINI_Y..MINI_Y + MINI_H).contains(&y) {
                return Some(if x >= 360.0 - SIDE - MINI_H { Hit::MiniKey } else { Hit::Mini });
            }
        }
        let (top, bottom) = self.s_window(s);
        // (the places on their way from one to the other: what is on them is not touched)
        if y < top || y >= bottom || (!page && !self.s_settled()) {
            return None;
        }
        let at = y - top + self.scroll.offset();
        let page = self.s_page(s);
        let n = page.spots.iter().position(|&(_, sx, sy, w, h)| x >= sx && x < sx + w && at >= sy && at < sy + h)?;
        Some(match page.spots[n].0 {
            Spot::Make => Hit::Generate,
            Spot::PlayAll => Hit::PlayAll,
            Spot::Field => Hit::Search,
            Spot::Clear => Hit::Clear,
            Spot::Track(row) => Hit::Row(row),
            _ => Hit::Item(n),
        })
    }

    /// The places stand still on the one in view (the pages are not being carried or sliding).
    fn s_settled(&self) -> bool {
        !self.st.thumb.moving() && (self.st.thumb.value - self.st.place as f32).abs() < 0.001
    }

    /// The root of Studio's Music is in view: its places can be swiped between.
    pub(super) fn s_swipes(s: &Scene) -> bool {
        Self::studio() && matches!(s.view, View::Stations)
    }

    /// A touch on the root while its pages slide catches them where they are (true when it did).
    pub(super) fn s_catch(&mut self) -> bool {
        if !self.st.thumb.moving() {
            return false;
        }
        let at = self.st.thumb.value;
        self.st.thumb.set(at);
        true
    }

    /// Where the pages stood when a finger took them (in places).
    pub(super) fn s_pages_at(&self) -> f32 {
        self.st.thumb.value
    }

    /// The pages carried by a finger `dx` (logical px, the slop taken out) from where they stood
    /// (`from`, in places): one to one, rubber past the first and the last place.
    pub(super) fn s_carry_pages(&mut self, from: f32, dx: f32) {
        self.st.thumb.set(Self::s_carried(from, dx));
    }
    fn s_carried(from: f32, dx: f32) -> f32 {
        let v = from - dx / 360.0;
        let last = (PLACES.len() - 1) as f32;
        let give = |over: f32| fp::spring::rubberband(over * 360.0, 360.0 * RUBBER) / 360.0;
        if v < 0.0 { -give(-v) } else if v > last { last + give(v - last) } else { v }
    }

    /// The pages let go at `vx` (logical px a second) after a finger carried them `by` from `from`
    /// (None: it only caught them, and they go on to the nearer place): where they would come to
    /// rest from where the finger is chooses the place (interactions.musicPlaces), and they settle
    /// there from where they are seen, at the hand's speed.
    pub(super) fn s_let_pages_go(&mut self, from: f32, vx: f32, by: Option<f32>) {
        let last = PLACES.len() - 1;
        let moved = by.is_some();
        let v = by.map_or(self.st.thumb.value, |dx| Self::s_carried(from, dx));
        let to = if !moved {
            v.round().clamp(0.0, last as f32) as usize
        } else {
            let start = from.round().clamp(0.0, last as f32) as usize;
            let rest = v - fp::spring::project(vx, gesture::DECELERATION_FAST) / 360.0;
            let mut to = rest.round().clamp(0.0, last as f32) as usize;
            if vx.abs() > FLING && to == start {
                to = if vx < 0.0 { (start + 1).min(last) } else { start.saturating_sub(1) };
            }
            if (v - start as f32).abs() < 1.0 - COMMIT && vx.abs() <= FLING {
                to = start;
            }
            to
        };
        self.st.thumb.to(to as f32, if moved { -vx / 360.0 } else { 0.0 });
        self.s_switch(to);
    }

    /// The place in view becomes `to`: the words and the scroll of each place go with it, the
    /// keyboard goes, and the change is felt.
    fn s_switch(&mut self, to: usize) {
        if to == self.st.place {
            return;
        }
        std::mem::swap(&mut self.search, &mut self.st.other_search);
        let here = self.scroll.offset();
        self.scroll.set(self.st.other_scroll);
        self.st.other_scroll = here;
        self.st.place = to;
        self.set_typing(false);
        fp::feel::haptic("tick");
    }

    /// Where the tape line puts the tape for a finger at `x`.
    fn s_line_ms(x: f32, s: &Scene) -> u64 {
        let length = s.current.map_or(0, |t| t.duration_ms) as f32;
        (((x - LINE_X) / LINE_W).clamp(0.0, 1.0) * length) as u64
    }

    pub(super) fn s_drag_at(&self, s: &Scene, x: f32, y: f32) -> Drag {
        if *s.view == View::NowPlaying {
            let d = deck(s.output.is_some());
            return if y >= d.volume - 4.0 {
                Drag::Volume
            } else if (d.line - 12.0..d.line + 50.0).contains(&y) && s.current.is_some() {
                Drag::Scale(Self::s_line_ms(x, s))
            } else if y >= d.face.0 && y < d.face.1 {
                Drag::Grille
            } else if y < d.face.0 {
                Drag::Handle
            } else {
                Drag::None
            };
        }
        let (top, bottom) = self.s_window(s);
        if y >= top && y < bottom { Drag::Scroll } else { Drag::None }
    }

    /// A finger comes down on the volume: it gets thicker, and goes nowhere yet.
    pub(super) fn s_volume_down(&mut self, x: f32) {
        self.st.volume.down(x - VOLUME_X);
    }
    /// It goes along it from here on: the level it asks for (0 to 15).
    pub(super) fn s_volume_begins(&mut self, x: f32) {
        self.st.volume.begins(x - VOLUME_X);
    }
    pub(super) fn s_volume_drag(&mut self, x: f32) -> u32 {
        self.st.volume.pull(x - VOLUME_X).map(fp::feel::haptic);
        self.s_volume_level()
    }
    /// Let go at `speed` points a second; or it only touched, there: then it goes where it was touched.
    pub(super) fn s_volume_up(&mut self, touched: Option<f32>, speed: f32) -> u32 {
        let feel = match touched {
            Some(x) => self.st.volume.tap(x - VOLUME_X),
            None => self.st.volume.up(speed),
        };
        feel.map(fp::feel::haptic);
        self.s_volume_level()
    }
    fn s_volume_level(&self) -> u32 {
        (self.st.volume.level() * slider::STEPS as f32).round() as u32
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
                    // (9 Dec, the iOS audit) chosen again mid-slide, the white tile turns from where
                    // it has got to with the speed it has there, as Missions' does, not from rest;
                    // (item 42) the pages go with it, each keeping its scroll
                    let now = violet::frame::time();
                    self.st.thumb.advance(now, &spring::MOVE, 0.002);
                    let speed = self.st.thumb.velocity;
                    self.st.thumb.to(i as f32, speed);
                    self.s_switch(i);
                }
                return None;
            }
            Hit::Item(n) => match self.s_page(s).spots.get(n)?.0 {
                Spot::Favs => Action::OpenFavorites,
                // (item 42) a genre opens its own page from the right
                Spot::Genre(g) => Action::OpenGenre(tapes::genres(s.tracks).get(g)?.to_string()),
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
        let dt = self.st.stepped.replace(now).map_or(1.0 / 60.0, |was| now.saturating_duration_since(was).as_secs_f32()).min(1.0 / 20.0);
        if self.st.volume.moving() {
            self.st.volume.step(dt, still()).map(fp::feel::haptic);
        }
        let (boil, ring) = self.s_steps(now);
        self.st.due = (self.st.boiling && boil != self.st.drawn.0) || (self.st.ringing && ring != self.st.drawn.1);
    }

    /// The step the drawings are at since the page came (the last one is their rest), and the ring's frame.
    fn s_steps(&self, now: Instant) -> (u64, u64) {
        let since = |at: Instant| now.saturating_duration_since(at).as_secs_f64();
        ((since(self.st.came).min(p::BOILS) * p::STEPS) as u64, (since(self.began) * RING_FPS as f64) as u64)
    }

    pub(super) fn s_moving(&self) -> bool {
        let now = violet::frame::time();
        self.st.thumb.moving() || self.st.held.moving(now) || self.st.easing || self.st.volume.moving()
    }

    /// What says what lives on the screen in view, which drawing another one changes; and as it was.
    pub(super) fn s_lives(&self) -> (bool, bool, (u64, u64), bool, bool, Option<String>, bool) {
        let st = &self.st;
        (st.boiling, st.ringing, st.drawn, st.due, st.easing, st.shown.clone(), st.shown_playing)
    }
    pub(super) fn s_lives_again(&mut self, was: (bool, bool, (u64, u64), bool, bool, Option<String>, bool)) {
        let st = &mut self.st;
        (st.boiling, st.ringing, st.drawn, st.due, st.easing, st.shown, st.shown_playing) = was;
    }

    /// How long until the next boil step or ring frame, when one is on the screen.
    pub(super) fn s_wait(&self) -> Option<Duration> {
        let now = violet::frame::time();
        let next = |since: Instant, fps: f64| {
            let t = now.saturating_duration_since(since).as_secs_f64();
            Duration::from_secs_f64(((t * fps).floor() + 1.0) / fps - t)
        };
        [self.st.boiling.then(|| next(self.st.came, p::STEPS)), self.st.ringing.then(|| next(self.began, RING_FPS as f64))].into_iter().flatten().min()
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

    /// Where what scrolls goes softly out of sight: under the time, or under the way back of a page over the others, and over the highest thing at the foot.
    fn s_edges(&self, s: &Scene) -> fp::edges::Page {
        let off = fp::snap(self.scroll.offset());
        if matches!(s.view, View::Playlist(_)) {
            return fp::edges::Page::new().head(st::HEAD_END, off);
        }
        fp::edges::Page::new().head(fp::edges::TIME, off).foot_to(self.s_foot_top(s), self.s_low(s), self.s_most_scroll(s) - off)
    }

    pub(super) fn s_paint(&mut self, cv: &mut Canvas, s: &Scene) {
        cv.in_the_dark(fp::look::exchanged());
        // (what scrolls lays its own ground: a little more than what is drawn, where its edges are)
        if matches!(s.view, View::NowPlaying) {
            st::page(cv);
        }
        self.st.boiling = false;
        self.st.ringing = false;
        match s.view {
            View::NowPlaying => self.s_player(cv, s),
            View::Playlist(_) => self.s_page_over(cv, s),
            _ => self.s_root(cv, s),
        }
        self.st.drawn = self.s_steps(violet::frame::time());
        self.st.due = false;
        self.st.shown = s.current.map(|t| t.id.clone());
        self.st.shown_playing = s.playing;
    }

    /// Only what boils and what rings, drawn again where it stands, and shown.
    pub fn live_frame(&mut self, cv: &mut Canvas, s: &Scene, screen: &mut violet::Screen) {
        let now = self.s_steps(violet::frame::time());
        let (boil, ring) = (self.st.boiling && now.0 != self.st.drawn.0, self.st.ringing && now.1 != self.st.drawn.1);
        let (top, bottom) = self.s_window(s);
        let off = fp::snap(self.scroll.offset());
        let page = self.s_page(s);
        // the rows of what changes: the drawings at a step of the boil, the ring at its frame
        let mut rows: Vec<(f32, f32)> = Vec::new();
        for &(spot, _, y, _, h) in &page.spots {
            let y = top + y - off;
            if y + h <= top || y >= bottom {
                continue;
            }
            match spot {
                // the drawing of Favourites or of a genre; the ring of the agent's key
                Spot::Favs | Spot::Genre(_) if boil => rows.push((y + SKETCH_IN, SKETCH)),
                Spot::Make if ring => rows.push((y, h)),
                _ => {}
            }
        }
        if let (View::Playlist(PlaylistKind::Genre(_) | PlaylistKind::Favorites), true) = (s.view, boil) {
            rows.push((HEADS_TOP - off, HEADS));
        }
        // while a track plays its pictures live: the tape's row (Tapes, a genre), the mini player
        let mut foot = None;
        if let (true, Some(c)) = (s.playing, s.current) {
            let all = tapes::tapes(s.tracks);
            for &(spot, _, y, _, h) in &page.spots {
                let y = top + y - off;
                if let Spot::Tape(i) = spot {
                    if y + h > top && y < bottom && all.get(i).is_some_and(|t| t.holds(c)) {
                        rows.push((y + (ROW_H - PICTURE_W) / 2.0, PICTURE_W));
                    }
                }
            }
            if !matches!(s.view, View::Playlist(_)) {
                foot = Some(fp::bounds(0.0, MINI_Y + 12.0, 360.0, 40.0));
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

    fn s_make_word(&self, s: &Scene) -> String {
        match s.view {
            View::Playlist(PlaylistKind::Genre(g)) => format!("Make a {g} tape"),
            _ => "Make a mixtape".into(),
        }
    }

    /// How a key stands under the finger.
    fn s_stands(&self, hit: Hit) -> Pressed {
        Pressed { tone: self.tone(hit), grow: self.travel(hit) / fp::tokens::press::TRAVEL }
    }
    /// The dark key of a page: Play, or one with Violet's ring that hands work to her.
    fn s_key(&self, cv: &mut Canvas, [x, y, w]: [f32; 3], says: &Says, hit: Hit) {
        p::key(cv, &self.k.f, [x, y, w], st::FOOT_CORNER, says, Look::DARK, self.s_stands(hit), self.seconds());
    }

    /// A drawing by hand. It moves for a while after its page came, and rests (`p::boils`).
    fn s_drawing(&mut self, cv: &mut Canvas, name: &str, x: f32, y: f32, side: f32, ink: Color) {
        let been = if still() { p::BOILS } else { violet::frame::time().saturating_duration_since(self.st.came).as_secs_f64() };
        let seed = (p::boils(been, sketch::SEEDS) + sketch::phase(name)) % sketch::SEEDS;
        sketch::draw(cv, name, seed, x, y, side, ink);
        self.st.boiling |= been < p::BOILS;
    }

    /// (9 Dec, evening, the scroll edge: faceplate 3b48da0) the top of the highest thing at the
    /// foot: the mini player, else the places; while the search's keyboard is up, the window's foot.
    fn s_foot_top(&self, s: &Scene) -> f32 {
        if self.up() > 0.0 {
            self.s_window(s).1
        } else if s.current.is_some() {
            PLACES_Y - 4.0 - MINI_H
        } else {
            PLACES_Y
        }
    }

    /// How far what scrolls runs down: on under the foot to the screen's bottom edge (the places
    /// and the player float over it), but never under the search's keyboard.
    fn s_low(&self, s: &Scene) -> f32 {
        if self.up() > 0.0 { self.s_window(s).1 } else { 800.0 }
    }

    /// The root: the places side by side (the one in view, and while a finger carries them or
    /// they slide, the other beside it), each with its name scrolling with it; the mini player and
    /// the places at the foot, the white tile where the pages stand.
    fn s_root(&mut self, cv: &mut Canvas, s: &Scene) {
        let (top, bottom) = self.s_window(s);
        // a search that leaves the page shorter: the page keeps to its end as it shrinks (as the
        // browser keeps its scroll inside what there is), unless a finger or a throw carries it
        let most = self.s_most_scroll(s);
        if self.scroll.offset() > most && !self.scroll.moving() && self.down.is_none() {
            self.scroll.set(most);
        }
        let clip = cv.clip();
        // (9 Dec, evening, the scroll edge) what scrolls runs on under the foot to the screen's
        // bottom edge; the places and the player float over it
        let low = self.s_low(s);
        let edge = self.s_edges(s).under(cv);
        st::page(cv);
        let window = cv.clip().intersect(fp::bounds(0.0, top, 360.0, low - top));
        let at = self.st.thumb.value;
        for place in 0..PLACES.len() {
            let ox = fp::snap((place as f32 - at) * 360.0);
            if ox.abs() >= 360.0 {
                continue;
            }
            let here = place == self.st.place;
            let search = if here { self.search.clone() } else { self.st.other_search.clone() };
            let off = if here {
                self.scroll.offset()
            } else {
                self.st.other_scroll.min((self.s_page_of(s, place, &search).height - (bottom - top)).max(0.0))
            };
            cv.set_clip(window.intersect(fp::bounds(ox, top, 360.0, low - top)));
            self.st.ox = ox;
            self.s_place_page(cv, s, place, &search, fp::snap(off), here, top, low);
        }
        self.st.ox = 0.0;
        edge.lay(cv);
        debug_assert_eq!(cv.clip(), clip);
        if s.current.is_some() {
            self.s_mini(cv, s, MINI_Y);
        }
        p::places(cv, &self.k.f, PLACES_Y, &PLACES, st::at(self.st.thumb.value * 360.0) / 360.0);
        if self.typing || self.keys.moving() {
            // the keyboard of the search field, over the foot
            self.keys.draw_grey(cv, self.k.fonts());
        }
    }

    /// One place's page, `self.st.ox` to the side, scrolled `off`: its name, its head (the first page's figure and field, Tapes' field), its rows. `here`: it is the place in view
    /// (its keys can be held).
    #[allow(clippy::too_many_arguments)]
    fn s_place_page(&mut self, cv: &mut Canvas, s: &Scene, place: usize, search: &str, off: f32, here: bool, top: f32, bottom: f32) {
        let ox = self.st.ox;
        let shift = cv.shift_by(-fp::px(off));
        let up = top - off;
        let (genres, all) = (tapes::genres(s.tracks), tapes::tapes(s.tracks));
        kit::name(cv, &self.k.f, if place == 0 { "Music" } else { "Tapes" }, ox, up + st::NAME_TOP);
        if place == 0 {
            kit::figure(cv, &self.k.f, [&s.tracks.len().to_string(), ""], &format!("titles, {} tapes", all.len()), ox, up + st::BELOW);
        }
        let page = self.s_page_of(s, place, search);
        for (y, name, count) in &page.labels {
            kit::group(cv, &self.k.f, name, ox, up + y);
            kit::ends(cv, &self.k.f, count, ox, up + y, SOFT);
        }
        for (n, &(spot, x, y, w, h)) in page.spots.iter().enumerate() {
            let (x, y) = (x + ox, y + up);
            if y + h <= top || y >= bottom {
                continue;
            }
            // (9 Dec, item 38) at once under the finger, fading back once let go
            let held = if here { self.tone(Hit::Item(n)) } else { 0.0 };
            match spot {
                Spot::Field => kit::field(cv, &self.k.f, [x, y, w], "search", if place == 0 { "Search music" } else { "Search tapes" }, search, if here && self.typing { kit::Writes::Field } else { kit::Writes::NO }),
                Spot::Tape(t) => self.s_tape_row(cv, s, &all[t], x, y, held),
                Spot::Make => {
                    self.s_key(cv, [x, y, w], &Says::violet(self.s_make_word(s)), Hit::Generate);
                    self.st.ringing = !still();
                }
                Spot::Favs => {
                    let favs = tapes::favorite_indices(s.tracks);
                    let ms: u64 = favs.iter().map(|&i| s.tracks[i].duration_ms).sum();
                    let line = if favs.is_empty() { "None yet".to_string() } else { format!("{}, {} min", many(favs.len(), "title"), mins(ms)) };
                    self.s_sketch_row(cv, "Favourites", "Favourites", &line, y, held);
                }
                Spot::Genre(g) => {
                    let mine: Vec<&tapes::Tape> = all.iter().filter(|t| t.genre == genres[g]).collect();
                    let titles: usize = mine.iter().map(|t| t.tracks.len()).sum();
                    self.s_sketch_row(cv, genres[g], genres[g], &format!("{}, {}", many(mine.len(), "tape"), many(titles, "title")), y, held);
                }
                Spot::Found(i) => {
                    let t = &s.tracks[i];
                    self.s_title_row(cv, [x, y, w, h], st::pressed_fill(TILE, PRESSED, held), &t.title, &tapes::tape_of(t), &time(t.duration_ms));
                }
                _ => {}
            }
        }
        if page.spots.iter().all(|p| matches!(p.0, Spot::Field | Spot::Clear)) {
            kit::empty(cv, &self.k.f, "Nothing found", ox, up + if place == 0 { HEAD_END } else { TAPES_ROWS });
        }
        cv.set_shift_y(shift);
    }

    /// Favourites or a genre: its name, what is in it, its drawing.
    fn s_sketch_row(&mut self, cv: &mut Canvas, drawing: &str, name: &str, line: &str, y: f32, held: f32) {
        let ox = self.st.ox;
        kit::tile(cv, [EDGE + ox, y, kit::W, ROW_H], st::pressed_fill(TILE, PRESSED, held));
        kit::lines(cv, &self.k.f, [y, ROW_H], COLUMN + ox, SKETCH_X - st::BESIDE - COLUMN, &[(name, INK), (line, SOFT_TILE)]);
        self.s_drawing(cv, drawing, SKETCH_X + ox, y + SKETCH_IN, SKETCH, PICTURE);
    }

    /// A title: alone, or over its tape; how long it is at the end.
    fn s_title_row(&self, cv: &mut Canvas, [x, y, w, h]: [f32; 4], fill: Color, title: &str, tape: &str, length: &str) {
        let (f, right) = (&self.k.f, x + w - st::IN);
        kit::tile(cv, [x, y, w, h], fill);
        let left = x + st::IN;
        kit::lines(cv, f, [y, h], left, right - f.width(body(), length) - st::BESIDE - left, &[(title, INK), (tape, SOFT_TILE)]);
        tabular(f, cv, length, right - tabular_width(f, length), y + (h - 20.0) / 2.0, SOFT_TILE);
    }

    /// A tape: its name, what is on it, its picture.
    fn s_tape_row(&mut self, cv: &mut Canvas, s: &Scene, t: &tapes::Tape, x: f32, y: f32, held: f32) {
        let here = s.current.filter(|c| t.holds(c));
        kit::tile(cv, [x, y, kit::W, ROW_H], st::pressed_fill(if here.is_some() { NOW } else { TILE }, PRESSED, held));
        let dx = x - EDGE;
        kit::lines(cv, &self.k.f, [y, ROW_H], COLUMN + dx, PICTURE_X - st::BESIDE - COLUMN, &[(&t.name, INK), (&summary(t), SOFT_TILE)]);
        // the tape that plays shows what plays; the others the picture of their first track
        let shown = here.unwrap_or(t.tracks[0]);
        self.grille(cv, shown, s, PICTURE_X + dx, y + (ROW_H - PICTURE_W) / 2.0, PICTURE_W, 13, PICTURE);
    }

    /// What plays, over the places: its picture as far in as it has over and under it, its name over its tape, a black disc.
    fn s_mini(&mut self, cv: &mut Canvas, s: &Scene, y: f32) {
        let Some(t) = s.current else { return };
        let pressed = self.tone(Hit::Mini);
        st::soft(cv, SIDE, y, 360.0 - 2.0 * SIDE, MINI_H, st::FOOT_CORNER, st::pressed_fill(TILE, PRESSED, pressed));
        let inside = (MINI_H - 40.0) / 2.0;
        self.grille(cv, t, s, SIDE + inside, y + inside, 40.0, 13, PICTURE);
        let (text, disc) = (SIDE + inside + 40.0 + st::BESIDE, 360.0 - SIDE - MINI_H / 2.0);
        kit::lines(cv, &self.k.f, [y, MINI_H], text, disc - 22.0 - st::BESIDE - text, &[(&t.title, INK), (&tapes::tape_of(t), SOFT_TILE)]);
        self.s_round(cv, [disc, y + MINI_H / 2.0, 22.0], if s.playing { "pause" } else { "play" }, 20.0, true, Hit::MiniKey);
    }

    /// A round key of the player, its middle and its radius given: black, or grey.
    fn s_round(&self, cv: &mut Canvas, [cx, cy, r]: [f32; 3], sign: &str, side: f32, dark: bool, hit: Hit) {
        let stands = self.s_stands(hit);
        let (fill, ink) = if dark { (st::pressed_fill(KEY, KEY_PRESSED, stands.tone), ON_KEY) } else { (st::pressed_fill(TILE, PRESSED, stands.tone), INK) };
        let (x, y, radius) = stands.circle(cx, cy, r);
        cv.circle(x * SCALE, y * SCALE, radius * SCALE, fill);
        let side = side * stands.scale(2.0 * r, 2.0 * r);
        fp::icon(cv, sign, x - side / 2.0, y - side / 2.0, side, ink);
    }

    /// A genre's page, a tape's or Favourites': what it is about beside the way back, then its titles.
    fn s_page_over(&mut self, cv: &mut Canvas, s: &Scene) {
        let View::Playlist(kind) = s.view else { return };
        let (top, bottom) = self.s_window(s);
        let off = fp::snap(self.scroll.offset());
        let clip = cv.clip();
        // what scrolls goes on up under the back key, which floats over it
        let edge = self.s_edges(s).under(cv);
        st::page(cv);
        cv.set_clip(cv.clip().intersect(fp::bounds(0.0, 0.0, 360.0, bottom)));
        let shift = cv.shift_by(-fp::px(off));
        let all = tapes::tapes(s.tracks);
        let head = -off;
        let mut none = None;
        let (name, line) = match kind {
            PlaylistKind::Genre(g) => {
                self.s_drawing(cv, g, 180.0 - HEADS / 2.0, head + HEADS_TOP, HEADS, PICTURE);
                let mine: Vec<&tapes::Tape> = all.iter().filter(|t| t.genre == g.as_str()).collect();
                let titles = mine.iter().map(|t| t.tracks.len()).sum::<usize>();
                none = mine.is_empty().then_some("No tapes yet");
                (g.to_string(), format!("{}, {}", many(mine.len(), "tape"), many(titles, "title")))
            }
            PlaylistKind::Favorites => {
                self.s_drawing(cv, "Favourites", 180.0 - HEADS / 2.0, head + HEADS_TOP, HEADS, PICTURE);
                let ms: u64 = s.filtered.iter().map(|&i| s.tracks[i].duration_ms).sum();
                none = s.filtered.is_empty().then_some("Tap the heart in the player to keep a title here");
                ("Favourites".into(), if s.filtered.is_empty() { "None yet".into() } else { format!("{}, {} min", many(s.filtered.len(), "title"), mins(ms)) })
            }
            PlaylistKind::Tape(genre, name) => match all.iter().find(|t| t.genre == genre.as_str() && &t.name == name) {
                Some(t) => {
                    self.grille(cv, t.tracks[0], s, 180.0 - HEADS / 2.0, head + HEADS_TOP, HEADS, 13, PICTURE);
                    (t.name.clone(), summary(t))
                }
                None => Default::default(),
            },
            _ => Default::default(),
        };
        let f = &self.k.f;
        p::mid(cv, f, p::title(), &f.fit(p::title(), &name, LINE_W), 180.0, head + HEADS_NAME, INK);
        p::mid(cv, f, body(), &f.fit(body(), &line, LINE_W), 180.0, head + HEADS_LINE, SOFT);
        if let Some(none) = none {
            kit::empty(cv, f, none, 0.0, head + HEADS_END - 20.0);
        }
        let page = self.s_page(s);
        // (a genre's page) the name of each tape over its titles, its count at the right
        for (y, name, count) in &page.labels {
            kit::group(cv, f, name, 0.0, head + y);
            kit::ends(cv, f, count, 0.0, head + y, SOFT);
        }
        for (n, &(spot, x, y, w, h)) in page.spots.iter().enumerate() {
            let y = head + y;
            if y + h <= top || y >= bottom {
                continue;
            }
            match spot {
                Spot::Tape(t) => self.s_tape_row(cv, s, &all[t], x, y, self.tone(Hit::Item(n))),
                Spot::Make => {
                    self.s_key(cv, [x, y, w], &Says::violet(self.s_make_word(s)), Hit::Generate);
                    self.st.ringing = !still();
                }
                Spot::PlayAll => kit::key(cv, &self.k.f, [x, y, w], "Play", Look::DARK, self.s_stands(Hit::PlayAll), |cv, x, y, side, ink| fp::icon(cv, "play", x, y, side, ink)),
                Spot::Track(row) => {
                    let Some(&i) = s.filtered.get(row) else { continue };
                    let t = &s.tracks[i];
                    let now = s.current.is_some_and(|c| c.id == t.id);
                    let fill = st::pressed_fill(if now { NOW } else { TILE }, PRESSED, self.tone(Hit::Row(row)));
                    // (a favourite says which tape it is from)
                    let tape = if matches!(kind, PlaylistKind::Favorites) { tapes::tape_of(t).into_owned() } else { String::new() };
                    self.s_title_row(cv, [x, y, w, h], fill, &t.title, &tape, &time(t.duration_ms));
                }
                _ => {}
            }
        }
        cv.set_shift_y(shift);
        edge.lay(cv);
        debug_assert_eq!(cv.clip(), clip);
        kit::head_key(cv, kit::KEY_LEFT, "left", self.s_stands(Hit::Back));
    }

    /// The player: close, where it plays from, the grille, the title, the tape line, three round keys, the volume.
    fn s_player(&mut self, cv: &mut Canvas, s: &Scene) {
        let d = deck(s.output.is_some());
        kit::head_key(cv, kit::KEY_LEFT, "down", self.s_stands(Hit::Close));
        let Some(t) = s.current else { return };
        let f = &self.k.f;
        let style = body();
        // (two lines, as high together as the round keys beside them)
        p::mid(cv, f, style, "Playing from", 180.0, 46.0, SOFT);
        p::mid(cv, f, style, &f.fit(style, &tapes::tape_of(t), 220.0), 180.0, 66.0, INK);
        // the heart at the right: an outline, filled once the title is kept
        let stands = self.s_stands(Hit::PlayerHeart);
        kit::head_key(cv, kit::KEY_RIGHT, "", stands);
        let side = 20.0 * stands.scale(44.0, 44.0);
        heart(cv, kit::KEY_RIGHT + 22.0 - side / 2.0, 66.0 - side / 2.0, side, t.favorite.then_some(INK), Some((INK, 1.6)));
        if let Some(name) = s.output {
            self.s_output(cv, name);
        }
        self.s_face(cv, s, t);
        self.s_title(cv, t);
        self.s_line(cv, s, t);
        let mid = d.keys + 42.0;
        self.s_round(cv, [78.0, mid, 32.0], "prev", 24.0, false, Hit::Prev);
        self.s_round(cv, [180.0, mid, 42.0], if s.playing { "pause" } else { "play" }, 24.0, true, Hit::Play);
        self.s_round(cv, [282.0, mid, 32.0], "next", 24.0, false, Hit::Next);
        self.s_volume(cv, s);
    }

    /// Where the output's pill stands (points): as wide as its sign and its word, in the middle.
    pub(super) fn s_output_at(&self, name: &str) -> [f32; 4] {
        let w = (p::PILL_IN - 4.0 + OUTPUT_SIGN + 8.0 + self.k.f.width(body(), name) + p::PILL_IN).round();
        [((360.0 - w) / 2.0).round(), OUTPUT_Y, w, OUTPUT_H]
    }
    /// What the sound plays on, as Audio has it (whatever is paired); a touch leads to where that is chosen.
    fn s_output(&self, cv: &mut Canvas, name: &str) {
        let [x, y, w, h] = self.s_output_at(name);
        let stands = self.s_stands(Hit::Output);
        let (px, py, pw, ph) = stands.rect(x, y, w, h);
        cv.round_rect(st::rect(px, py, pw, ph), ph / 2.0 * SCALE, st::pressed_fill(TILE, PRESSED, stands.tone));
        fp::icon(cv, match name { "Bluetooth" => "bluetooth", "Headphones" => "headphones", _ => "volume" }, x + p::PILL_IN - 4.0, y + (h - OUTPUT_SIGN) / 2.0, OUTPUT_SIGN, INK);
        self.k.f.label(cv, body(), name, x + p::PILL_IN - 4.0 + OUTPUT_SIGN + 8.0, y + 10.0, INK);
    }

    /// The grille, carried by the finger or standing still.
    fn s_face(&mut self, cv: &mut Canvas, s: &Scene, t: &Track) {
        let (x, y, side) = deck(s.output.is_some()).grille;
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
        let (f, d) = (&self.k.f, deck(false));
        p::mid(cv, f, p::title(), &f.fit(p::title(), &t.title, LINE_W), 180.0, d.title, INK);
        p::mid(cv, f, body(), &f.fit(body(), &tapes::tape_of(t), LINE_W), 180.0, d.title + 22.0, SOFT);
    }

    /// The tape line: a bar 6 high (12 held), black as far as the tape has played, a knob of 22
    /// under the finger while it is held, the time played (black while held) and the length.
    fn s_line(&self, cv: &mut Canvas, s: &Scene, t: &Track) {
        let d = deck(s.output.is_some());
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
        tabular(&self.k.f, cv, &time(pos), LINE_X, times, mix(SOFT, INK, held));
        let length = time(t.duration_ms);
        tabular(&self.k.f, cv, &length, LINE_X + LINE_W - tabular_width(&self.k.f, &length), times, SOFT);
    }

    /// The volume, as in the control center: its sign, a line that gets thicker under a finger and gives at its ends, and its figure. What stands beside an end that gives goes along.
    fn s_volume(&mut self, cv: &mut Canvas, s: &Scene) {
        let mid = deck(false).volume + VOLUME_H / 2.0;
        // (somebody else set it: it goes there by itself)
        if !self.st.volume.held() {
            self.st.volume.set(s.volume.min(slider::STEPS) as f32 / slider::STEPS as f32);
        }
        let v = &self.st.volume;
        let ([left, right], shown) = (v.beside(), v.shown().clamp(0.0, 1.0));
        fp::icon(cv, fp::parts::following("volume", shown), COLUMN + left, mid - 10.0, 20.0, INK);
        v.draw(cv, &self.k.f, VOLUME_X, mid - slider::LINE.h / 2.0, &slider::PAGE, slider::Head::Nothing, "");
        // (one of the phone's sixteen, as a share of a hundred: the same number as in the control center)
        let figure = format!("{:.0}", (shown * slider::STEPS as f32).round() / slider::STEPS as f32 * 100.0);
        let wide = tabular_width(&self.k.f, &figure);
        let x = kit::LINE_END - wide;
        slider::beside(cv, (x - 1.0, mid - 11.0, wide + 2.0), right, SOFT, |cv, dx, dy, ink| tabular(&self.k.f, cv, &figure, x + dx, mid - 10.0 + dy, ink));
    }

    /// While a track plays, only what moves is drawn again: the grille, the time, the line.
    pub(super) fn s_playback_frame(&mut self, cv: &mut Canvas, s: &Scene, screen: &mut violet::Screen) {
        let Some(t) = s.current else { return };
        let d = deck(s.output.is_some());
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
            output: Some("Speaker"),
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

    /// The middle of row `n` of the list that begins at `first`, each `h` high.
    fn row(first: f32, n: usize, h: f32) -> f32 {
        first + n as f32 * (h + st::GAP) + h / 2.0
    }
    const GENRES: f32 = HEAD_END + ROW_H + st::APART + kit::UNDER_NAME;

    /// What a touch asks for where.
    #[test]
    fn a_touch_on_studio_asks_for_what_is_under_it() {
        let _look = studio();
        let mut tracks = library();
        crate::library::seed_favourites_into(&mut tracks);
        let mut face = Music::new();
        let first = View::Stations;
        let s = scene(&first, &tracks, &[], None);
        // Favourites, the whole row (its heart is a drawing, not a key), then the genres
        assert_eq!(tap(&mut face, &s, 100., row(HEAD_END, 0, ROW_H)), [Action::OpenFavorites]);
        assert_eq!(tap(&mut face, &s, 308., row(HEAD_END, 0, ROW_H)), [Action::OpenFavorites]);
        // (item 42) a genre opens its own page, nothing folds open in place
        assert_eq!(tap(&mut face, &s, 180., row(GENRES, 0, ROW_H)), [Action::OpenGenre("Future French House".into())]);
        assert_eq!(tap(&mut face, &s, 308., row(GENRES, 1, ROW_H)), [Action::OpenGenre("Latin House".into())]);
        // at the end of the page Make a mixtape stands clear of the places
        face.scroll.set(face.s_most_scroll(&s));
        let key = face.s_page(&s).spots.last().map(|p| p.2 - face.s_most_scroll(&s)).unwrap();
        assert!(key + KEY_H + PAGE_FOOT <= PLACES_Y - 3.0, "{key}");
        assert_eq!(tap(&mut face, &s, 180., key + 30.0), [Action::Ask("Make me a new mixtape".into())]);
        // Tapes, at the foot: its field, its rows
        assert!(tap(&mut face, &s, 264., 760.).is_empty());
        assert_eq!(face.st.place, 1);
        assert_eq!(face.scroll.offset(), 0., "Tapes' own scroll, at its top");
        std::thread::sleep(Duration::from_millis(600));
        face.tick();
        assert_eq!(tap(&mut face, &s, 180., row(TAPES_ROWS, 0, ROW_H)), [Action::OpenTape("Future French House".into(), "2 December".into())]);
        assert_eq!(tap(&mut face, &s, 180., row(TAPES_ROWS, 1, ROW_H)), [Action::OpenTape("Future French House".into(), "30 November".into())]);
        assert!(tap(&mut face, &s, 180., TAPES_FIELD + 28.0).is_empty() && face.typing, "the field takes the caret");
        face.set_typing(false);
        // with something playing the mini player stands over the places, the list ends at its top
        let s = scene(&first, &tracks, &[], Some(&tracks[0]));
        assert_eq!((face.s_window(&s), MINI_Y), ((0., 664.), 664.));
        assert_eq!(tap(&mut face, &s, 100., 696.), [Action::OpenPlayer]);
        assert_eq!(tap(&mut face, &s, 316., 696.), [Action::Toggle]);
        // a tape: Play, then its titles
        let tape = View::Playlist(PlaylistKind::Tape("Lo-Fi Hip-Hop".into(), "Field tape".into()));
        let s = scene(&tape, &tracks, &[0, 1, 2, 3], None);
        face.enter();
        let titles = HEADS_END + KEY_H + st::UNDER;
        assert_eq!(tap(&mut face, &s, 180., HEADS_END + 30.0), [Action::PlayRow(0)]);
        assert_eq!(tap(&mut face, &s, 180., row(titles, 1, st::LINE_H)), [Action::PlayRow(1)]);
        assert_eq!(tap(&mut face, &s, 34., 66.), [Action::Back]);
        // Favourites' page: the same, each title over its tape
        let favs = View::Playlist(PlaylistKind::Favorites);
        let kept = crate::tapes::favorite_indices(&tracks);
        let s = scene(&favs, &tracks, &kept, None);
        assert_eq!(tap(&mut face, &s, 180., HEADS_END + 30.0), [Action::PlayRow(0)]);
        assert_eq!(tap(&mut face, &s, 180., row(titles, 1, ROW_H)), [Action::PlayRow(1)]);
        // the player: close, its heart, the three keys (84 high from 628)
        let player = View::NowPlaying;
        let s = scene(&player, &tracks, &[0, 1, 2, 3], Some(&tracks[1]));
        assert_eq!(tap(&mut face, &s, 34., 66.), [Action::ClosePlayer]);
        assert_eq!(tap(&mut face, &s, 326., 66.), [Action::ToggleCurrentFavorite]);
        // what the sound plays on, under where it plays from; a finger that goes off it chooses nothing
        assert_eq!(tap(&mut face, &s, 180., 120.), [Action::ChooseOutput]);
        assert!(tap(&mut face, &s, 180., 66.).is_empty());
        assert!(face.touch(TOUCH_DOWN, 360, 240, &s).is_empty());
        assert!(face.touch(TOUCH_UP, 640, 240, &s).is_empty());
        let none = Scene { output: None, ..scene(&player, &tracks, &[0, 1, 2, 3], Some(&tracks[1])) };
        assert!(tap(&mut face, &none, 180., 120.).is_empty(), "a system that does not tell has no such key");
        assert_eq!(tap(&mut face, &s, 78., 670.), [Action::Step(-1)]);
        assert_eq!(tap(&mut face, &s, 180., 670.), [Action::Toggle]);
        assert_eq!(tap(&mut face, &s, 282., 670.), [Action::Step(1)]);
        // the volume: a touch that does not move puts it where it touched, on lifting
        assert!(face.touch(TOUCH_DOWN, 2 * 300, 2 * 760, &s).is_empty(), "held, not moved yet");
        assert_eq!(face.touch(TOUCH_UP, 2 * 300, 2 * 760, &s), [Action::Volume(15)]);
    }

    /// (9 Dec, item 42) a genre's page: Play, then its titles under the names of their tapes, the agent's key; a title plays its place in the genre's list. Groups stand farther from
    /// each other than from their names, and those farther than two rows.
    #[test]
    fn a_genre_s_page_lists_its_titles_under_their_tapes() {
        let _look = studio();
        let tracks = library();
        let mut face = Music::new();
        let view = View::Playlist(PlaylistKind::Genre("Future French House".into()));
        let filtered: Vec<usize> = (0..tracks.len()).filter(|&i| crate::tapes::genre_of(&tracks[i]) == "Future French House").collect();
        let s = scene(&view, &tracks, &filtered, None);
        face.enter();
        let page = face.s_page(&s);
        let first = HEADS_END + KEY_H + st::APART;
        let of = |n: f32| kit::UNDER_NAME + n * (st::LINE_H + st::GAP) - st::GAP + st::APART;
        let labels: Vec<(f32, &str, &str)> = page.labels.iter().map(|(y, a, b)| (*y, a.as_str(), b.as_str())).collect();
        assert_eq!(labels, [(first, "2 December", "5 titles"), (first + of(5.), "30 November", "4 titles")]);
        let rows: Vec<f32> = page.spots.iter().filter(|p| matches!(p.0, Spot::Track(_))).map(|p| p.2).collect();
        assert_eq!((rows.len(), rows[0], rows[5]), (9, first + kit::UNDER_NAME, first + of(5.) + kit::UNDER_NAME));
        let make = page.spots.iter().find(|p| p.0 == Spot::Make).unwrap().2;
        assert_eq!((make, page.height), (first + of(5.) + of(4.), make + KEY_H + PAGE_FOOT));
        assert_eq!(tap(&mut face, &s, 180., HEADS_END + 30.0), [Action::PlayRow(0)]);
        // the second tape's first title, wherever it stands in the genre's list
        let all = crate::tapes::tapes(&tracks);
        let second = all.iter().find(|t| t.genre == "Future French House" && t.name == "30 November").unwrap();
        let row = filtered.iter().position(|&i| tracks[i].id == second.tracks[0].id).unwrap();
        face.scroll.set(300.);
        assert_eq!(tap(&mut face, &s, 180., rows[5] + 30.0 - 300.), [Action::PlayRow(row)]);
        assert_eq!(tap(&mut face, &s, 34., 66.), [Action::Back]);
    }

    /// (9 Dec, item 42; owner-music-tapes-find) Tapes' own field: "jazz" finds the tapes of the
    /// two jazz genres; a search that finds nothing says so; the clear key empties the field. The
    /// first page's words stay its own.
    #[test]
    fn tapes_has_its_own_search() {
        let _look = studio();
        let tracks = library();
        let mut face = Music::new();
        let first = View::Stations;
        let s = scene(&first, &tracks, &[], None);
        face.search = "rain".into();
        assert!(tap(&mut face, &s, 264., 760.).is_empty());
        assert_eq!((face.search.as_str(), face.st.other_search.as_str()), ("", "rain"), "each place its own words");
        std::thread::sleep(Duration::from_millis(600));
        face.tick();
        face.search = "jazz".into();
        let all = crate::tapes::tapes(&tracks);
        let found: Vec<(&str, &str)> = Music::s_tapes_found(&s, &face.search).iter().map(|&i| (all[i].name.as_str(), all[i].genre)).collect();
        assert_eq!(found, [("Workshop", "Cool Jazz"), ("2 December", "Cool Jazz"), ("2 December", "Jazz Fusion"), ("30 November", "Jazz Fusion"), ("27 November", "Jazz Fusion")]);
        assert_eq!(tap(&mut face, &s, 180., row(TAPES_ROWS, 0, ROW_H)), [Action::OpenTape("Cool Jazz".into(), "Workshop".into())]);
        // nothing found: that is said, and there is nothing to touch under the field
        face.search = "zzz".into();
        assert!(Music::s_tapes_found(&s, &face.search).is_empty());
        assert!(tap(&mut face, &s, 180., 205.).is_empty());
        // the cross that clears it
        assert!(tap(&mut face, &s, 326., TAPES_FIELD + 28.0).is_empty());
        assert!(face.search.is_empty() && face.typing, "cleared, the caret in the field");
        // (28 December) what is looked for has a caret of its own: a held space bar leads it, and a letter is written where it stands
        face.search = "cool jazz".into();
        face.field.at_end();
        face.keys.stand();
        let mut cv = Canvas::new(violet::W, violet::H);
        let mut goes = |face: &mut Music, ms: u64| { let end = Instant::now() + Duration::from_millis(ms); while Instant::now() < end { face.tick(); face.draw(&mut cv, &s); std::thread::sleep(Duration::from_millis(6)); } };
        goes(&mut face, 60);
        let (x, y) = (360, keyboard::TOP + 422);
        face.touch(TOUCH_DOWN, x, y, &s);
        goes(&mut face, 650);
        face.touch(TOUCH_MOVE, x - 60, y, &s);
        goes(&mut face, 80);
        face.touch(TOUCH_UP, x - 60, y, &s);
        goes(&mut face, 300);
        let at = face.field.at(&face.search);
        assert!(at < 8 && face.search == "cool jazz", "{at} {}", face.search);
        face.type_key(keyboard::Key::Char('x'));
        assert_eq!(face.search.find('x'), Some(at));
        face.search.clear();
        face.field.clear();
        face.set_typing(false);
        // back on Genres its own words again
        assert!(tap(&mut face, &s, 96., 760.).is_empty());
        assert_eq!(face.search, "rain");
    }

    /// (9 Dec, item 42; owner-music-swipe; interactions.musicPlaces) a sideways drag on the places'
    /// pages carries them and the white tile one to one; let go short and slow they come back, past
    /// half or thrown they go on; a drag down scrolls the list as before.
    #[test]
    fn the_places_follow_a_sideways_finger() {
        let _look = studio();
        let tracks = library();
        let mut face = Music::new();
        let first = View::Stations;
        let s = scene(&first, &tracks, &[], None);
        let drag = |face: &mut Music, path: &[(f32, f32)], ms: u64| -> Vec<Action> {
            let mut asked = Vec::new();
            face.stamp = 0;
            asked.extend(face.touch(TOUCH_DOWN, (2. * path[0].0) as i32, (2. * path[0].1) as i32, &s));
            for &(x, y) in &path[1..] {
                std::thread::sleep(Duration::from_millis(ms));
                asked.extend(face.touch(TOUCH_MOVE, (2. * x) as i32, (2. * y) as i32, &s));
            }
            asked
        };
        // (where they are, the next picture says: where the finger was then)
        let looks = |face: &mut Music| {
            std::thread::sleep(Duration::from_millis(40));
            assert!(face.animating());
            face.led(violet::frame::time());
            assert!(!face.animating(), "a finger that rests asks for no more");
        };
        // half way, held: the pages and the tile at 0.5
        drag(&mut face, &[(300., 400.), (290., 400.), (250., 400.), (200., 400.), (150., 400.), (110., 400.)], 16);
        assert_eq!(face.down.as_ref().unwrap().drag, Drag::Swipe);
        looks(&mut face);
        assert!((face.st.thumb.value - 0.5).abs() < 0.01, "{}", face.st.thumb.value);
        // held still, then let go: it goes on to Tapes (half the way is enough)
        std::thread::sleep(Duration::from_millis(150));
        face.touch(TOUCH_MOVE, 220, 800, &s);
        std::thread::sleep(Duration::from_millis(150));
        face.touch(TOUCH_UP, 220, 800, &s);
        assert_eq!((face.st.place, face.st.thumb.target), (1, 1.0));
        std::thread::sleep(Duration::from_millis(700));
        face.tick();
        assert!((face.st.thumb.value - 1.0).abs() < 0.01 && !face.animating());
        // a short slow drag back toward Genres comes back to Tapes
        drag(&mut face, &[(60., 400.), (75., 400.), (90., 400.), (110., 400.)], 60);
        std::thread::sleep(Duration::from_millis(200));
        face.touch(TOUCH_MOVE, 220, 800, &s);
        std::thread::sleep(Duration::from_millis(120));
        face.touch(TOUCH_UP, 220, 800, &s);
        assert_eq!((face.st.place, face.st.thumb.target), (1, 1.0));
        std::thread::sleep(Duration::from_millis(700));
        face.tick();
        // the same thrown: Genres; past the first place the pages give as rubber
        drag(&mut face, &[(60., 400.), (80., 400.), (110., 400.), (150., 400.)], 16);
        face.touch(TOUCH_UP, 300, 800, &s);
        assert_eq!((face.st.place, face.st.thumb.target), (0, 0.0));
        std::thread::sleep(Duration::from_millis(700));
        face.tick();
        drag(&mut face, &[(60., 400.), (80., 400.), (160., 400.), (260., 400.), (340., 400.)], 16);
        looks(&mut face);
        assert!(face.st.thumb.value < 0.0 && face.st.thumb.value > -RUBBER, "rubber: {}", face.st.thumb.value);
        face.touch(TOUCH_UP, 680, 800, &s);
        assert_eq!(face.st.place, 0);
        std::thread::sleep(Duration::from_millis(700));
        face.tick();
        // down, not sideways: the list
        drag(&mut face, &[(180., 600.), (182., 580.), (183., 540.), (184., 500.)], 16);
        assert_eq!(face.down.as_ref().unwrap().drag, Drag::Scroll);
        face.touch(TOUCH_UP, 368, 1000, &s);
        assert_eq!(face.st.place, 0);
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
    /// whose name, tape or genre has it ("2 titles" for "rain"), as rows; a row plays it.
    #[test]
    fn studio_s_search_lists_the_titles_it_finds() {
        let _look = studio();
        let tracks = library();
        let mut face = Music::new();
        let first = View::Stations;
        let s = scene(&first, &tracks, &[], None);
        assert!(tap(&mut face, &s, 180., FIELD_TOP + 28.0).is_empty());
        assert!(face.typing, "the field has the caret");
        face.search = "rain".into();
        let found: Vec<&str> = Music::s_found(&s, &face.search).iter().map(|&i| tracks[i].title.as_str()).collect();
        assert_eq!(found, ["Rain check", "First train"]);
        let rain = tracks.iter().find(|t| t.title == "Rain check").unwrap().id.clone();
        face.set_typing(false);
        assert_eq!(tap(&mut face, &s, 180., row(FOUND_NAME + kit::UNDER_NAME, 0, ROW_H)), [Action::PlayTrack(rain)]);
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

    /// The drawings move for two seconds after they came, six times a second, and rest: nothing is drawn again while nobody does anything.
    #[test]
    fn the_genres_move_for_a_moment_and_rest() {
        let _look = studio();
        let tracks = library();
        let mut face = Music::new();
        let first = View::Stations;
        let s = scene(&first, &tracks, &[], None);
        let mut cv = Canvas::new(violet::W, violet::H);
        face.st.came = Instant::now() - Duration::from_millis(400);
        face.draw(&mut cv, &s);
        // (Make a mixtape's ring is out of sight, under the fold)
        assert!(face.st.boiling && !face.st.ringing && !face.animating());
        assert!(face.s_wait().is_some_and(|w| w <= Duration::from_millis(170)));
        let moved = cv.px.to_vec();
        face.st.came = Instant::now() - Duration::from_secs(3);
        face.tick();
        assert!(face.live_due(), "once more, to put them at rest");
        face.draw(&mut cv, &s);
        assert!(!face.st.boiling && face.s_wait().is_none(), "nothing wants a picture any more");
        let rests = cv.px.to_vec();
        face.draw(&mut cv, &s);
        assert!(rests[..] == cv.px[..] && moved != rests);
        tap(&mut face, &s, 264., 760.);
        assert!(face.animating(), "the white tile and the pages slide to Tapes");
    }

    /// MUSIC_SHOTS=dir: the player with what the sound plays on, in the light and in the dark.
    #[test]
    fn pictures_of_the_player() {
        let Ok(dir) = std::env::var("MUSIC_SHOTS") else { return };
        let _look = studio();
        let tracks = library();
        let view = View::NowPlaying;
        for dark in [false, true] {
            wear(settings_from(fp::look::PHONE_BASE));
            fp::look::exchange(dark);
            for output in [None, Some("Speaker"), Some("Headphones"), Some("Bluetooth")] {
                let mut face = Music::new();
                let s = Scene { output, pos_ms: 61_000, playing: true, ..scene(&view, &tracks, &[0, 1, 2, 3], Some(&tracks[1])) };
                let mut cv = Canvas::new(violet::W, violet::H);
                // (until the volume is where it stands)
                for _ in 0..40 {
                    face.draw(&mut cv, &s);
                    std::thread::sleep(Duration::from_millis(12));
                    face.tick();
                }
                let mut out = format!("P6 {} {} 255\n", cv.w, cv.h).into_bytes();
                out.extend(cv.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
                std::fs::write(format!("{dir}/music-{}{}.ppm", output.unwrap_or("none").to_lowercase(), if dark { "-dark" } else { "" }), out).unwrap();
            }
        }
        fp::look::exchange(false);
    }

    #[test]
    fn the_player_stands_on_the_same_columns_as_every_page() {
        let d = deck(false);
        assert_eq!((d.title, d.line, d.keys, d.volume), (496.0, 558.0, 628.0, 732.0));
        assert!((d.grille.0 + d.grille.2 / 2.0 - 180.0).abs() < 0.01 && (d.grille.1 + d.grille.2 / 2.0 - (st::HEAD_END + d.title) / 2.0).abs() < 0.01, "{:?}", d.grille);
        assert_eq!((LINE_X, LINE_X + LINE_W, VOLUME_X - 34.0), (32.0, 328.0, 32.0));
        // with what the sound plays on under the head the face is as large, in the middle of what is left, clear of the pill
        let with = deck(true);
        assert_eq!((with.title, with.grille.2), (d.title, d.grille.2));
        assert!(with.grille.1 - (OUTPUT_Y + OUTPUT_H) > 20.0 && (with.title - with.grille.1 - with.grille.2 - (with.grille.1 - with.face.0)).abs() < 0.01, "{:?}", with.grille);
        // a page about one thing: 12 between its picture and its name, `APART` before what one can do
        assert_eq!((HEADS_TOP, HEADS_NAME, HEADS_END), (44.0, 168.0, 242.0));
    }

    /// The volume is the line of the control center: under a finger it gets thicker and goes with the finger's way; past an end it gives; let go it comes to rest.
    #[test]
    fn the_volume_has_weight() {
        let _look = studio();
        let tracks = library();
        let mut face = Music::new();
        let player = View::NowPlaying;
        let s = scene(&player, &tracks, &[0, 1, 2, 3], Some(&tracks[1]));
        let mut cv = Canvas::new(violet::W, violet::H);
        face.draw(&mut cv, &s);
        for _ in 0..90 { std::thread::sleep(Duration::from_millis(8)); face.tick(); }
        assert!(!face.animating() && face.s_volume_level() == 12, "it stands where the phone's volume is");
        assert!(face.touch(TOUCH_DOWN, 2 * 200, 2 * 760, &s).is_empty(), "a touch alone moves nothing");
        assert!(face.animating(), "it gets thicker");
        assert!(face.touch(TOUCH_MOVE, 2 * 195, 2 * 760, &s).is_empty(), "inside the slop");
        // four of its fifteen steps to the left, past the slop
        let asked = face.touch(TOUCH_MOVE, (2.0 * (190.0 - 4.0 * VOLUME_W / 15.0)) as i32, 2 * 760, &s);
        assert_eq!(asked, [Action::Volume(8)]);
        // far past the end it gives, and no more than that
        assert_eq!(face.touch(TOUCH_MOVE, 2 * 358, 2 * 760, &s), [Action::Volume(15)]);
        for _ in 0..40 { std::thread::sleep(Duration::from_millis(8)); face.tick(); }
        assert!(face.st.volume.stretch()[1] > 2.0 && face.st.volume.thickness() < 15.0, "longer and slimmer: {:?}, {}", face.st.volume.stretch(), face.st.volume.thickness());
        let s = Scene { volume: 15, ..scene(&player, &tracks, &[0, 1, 2, 3], Some(&tracks[1])) };
        face.touch(TOUCH_UP, 2 * 358, 2 * 760, &s);
        for _ in 0..150 { std::thread::sleep(Duration::from_millis(8)); face.tick(); }
        assert!(face.st.volume.stretch() == [0.0, 0.0] && !face.animating(), "it rests: {:?}", face.st.volume.stretch());
    }

    /// `SHOTS=DIR cargo test -p music pictures`: every page there is, with DARK=1 in the dark.
    #[test]
    fn pictures() {
        if !kit::shots::wanted() {
            return;
        }
        let _look = studio();
        kit::shots::wear(&[]);
        let mut tracks = library();
        crate::library::seed_favourites_into(&mut tracks);
        let kept = crate::tapes::favorite_indices(&tracks);
        let house: Vec<usize> = (0..tracks.len()).filter(|&i| crate::tapes::genre_of(&tracks[i]) == "House").collect();
        let shoot = |name: &str, view: View, filtered: &[usize], plays: bool, change: &dyn Fn(&mut Music, &Scene)| {
            let mut face = Music::new();
            let s = scene(&view, &tracks, filtered, plays.then(|| &tracks[1]));
            face.enter();
            change(&mut face, &s);
            let mut cv = Canvas::new(violet::W, violet::H);
            face.draw(&mut cv, &s);
            for _ in 0..60 { std::thread::sleep(Duration::from_millis(8)); face.tick(); }
            face.draw(&mut cv, &s);
            kit::shots::keep(&format!("music-{name}"), &cv);
        };
        let still = |_: &mut Music, _: &Scene| {};
        shoot("1-first", View::Stations, &[], false, &still);
        shoot("2-scrolled", View::Stations, &[], true, &|f, _| f.scroll.set(180.0));
        shoot("3-end", View::Stations, &[], false, &|f, s| f.scroll.set(f.s_most_scroll(s)));
        shoot("4-found", View::Stations, &[], false, &|f, _| { f.set_typing(true); f.search = "rain".into() });
        shoot("5-nothing-found", View::Stations, &[], false, &|f, _| f.search = "zzz".into());
        shoot("6-tapes", View::Stations, &[], true, &|f, _| { f.st.place = 1; f.st.thumb.set(1.0) });
        shoot("7-genre", View::Playlist(PlaylistKind::Genre("House".into())), &house, false, &still);
        shoot("8-tape", View::Playlist(PlaylistKind::Tape("Lo-Fi Hip-Hop".into(), "Field tape".into())), &house, true, &still);
        shoot("9-favourites", View::Playlist(PlaylistKind::Favorites), &kept, false, &still);
        shoot("a-no-favourites", View::Playlist(PlaylistKind::Favorites), &[], false, &still);
        shoot("b-player", View::NowPlaying, &house, true, &still);
        shoot("c-between", View::Stations, &[], false, &|f, _| f.st.thumb.set(0.4));
    }

    #[test]
    fn the_line_settles_on_its_curve() {
        assert!(settle_curve(0.0).abs() < 1e-3 && (settle_curve(1.0) - 1.0).abs() < 1e-3);
        assert!(settle_curve(0.3) > 0.8, "quick at first: {}", settle_curve(0.3));
    }
}
