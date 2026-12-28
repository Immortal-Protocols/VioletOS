//! (9 Dec) The build on Home (Faceplate os/shell.js `drawHome`, os/looks.css `.os-building`,
//! `interactions.building`; references owner-building-ring, owner-building-plant): while the Mac
//! builds an app for the phone, one black tile stands first on Home, 84 high and 23 round, in
//! Home's margin, Home's gap under it; the tiles stand under it and scroll with it. In it the
//! picture moving (48 square, 20 in, 18 down: the agent's ring drawn by a pen, or a plant that
//! grows, `buildIcon`), "Building <Name>" and under it the stage the Mac reported (14/20, white
//! and white at 60 %, 84 in; one line each, cut with an ellipsis), and a 3 high line 20 in from each side, 12 over the foot, white at
//! 22 % filled in white by stage. While its Mac is away: the picture still, no line, its words at 82 %. A tap opens the agent.
//!
//! (25 December, the canvas's version 11, hm-build) Where the phone's top edge speaks, that card is not there: the app has
//! its place among the tiles from the first moment, behind Missions, where a new app comes in. A tile like the others, its
//! name, how far it is, and where its sign will stand Violet's ring, which goes over into the outline of a tile and closes
//! as far as that is (violet::faceplate::made; until version 22 her dots put its letter together there, and before that a
//! flower grew). A row of a list has the same. When the app is there the outline closes in its own tile, in the same
//! place, a light runs round it once, it goes, and the app's sign draws itself.
//!
//! What it says comes from the agent (violet::faceplate::building, the shared setting
//! `agent.build`); when the app is installed the tile goes and the app arrives on Home as any
//! new install does (land.rs `install_arrival`).
use std::cell::{Cell, RefCell};

use violet::faceplate::{self as fp, building::{Build, Stage}, dark, initial, interactions::building, made::{self, Form, Made, Moves, What}, marks, tokens::layout, Typography};
use violet::{Canvas, Color, Rect};

/// The tile's height and the line's (`interactions.building`, os/looks.css); its corner is that of all of Home's tiles.
pub const HEIGHT: f32 = building::HEIGHT;
const LINE: f32 = building::LINE;
/// Inside the tile (os/looks.css: padding 0 24 0 20, the picture 48, a gap of 16; the line 20 in,
/// 12 over the foot)
const PICTURE: (f32, f32, f32) = (20.0, 18.0, 48.0);
const WORDS_X: f32 = 84.0;
const WORDS_RIGHT: f32 = 24.0;
const LINE_IN: f32 = 20.0;
const LINE_UP: f32 = 12.0;
const BLACK: Color = 0xFF00_0000;
/// (the system's one scale: faceplate::dark)
const PRESSED: Color = dark::KEY;
const WHITE: Color = 0xFFFF_FFFF;
/// What is said, the line it is still to go; the words of one that stands still are white at 82 % (`.os-building.is-failed`).
const SAYS: Color = dark::SECOND;
const TRACK: Color = dark::DOWN;
const STILL: Color = 0xFFD1_D1D1;
/// In a tile: how far in its per cent stands. Round the box the flower grows in its line may bend this far beside it.
const SHARE_IN: f32 = 22.0;
const AIR: f32 = 6.0;
/// A picture of the panel (ms).
const PANEL: f64 = 1000.0 / 60.0;
/// So far on it has begun before Home saw it (nobody was at Home then): it stands there.
const BEGUN: f32 = 0.15;
/// The box a flower is made in, in a tile and in a row. In a tile its foot stands where the foot of a sign does, and its outermost petal as far in as a sign (`made::flower_reaches`).
const GROWS: (f32, f32) = (60.0, 38.0);
/// And her ring, as large as a sign, and what one sees of it that far from its middle; it is what stands there unless a flower was put on.
const ROUND: (f32, f32) = (54.0, 0.385);
/// Once it is closed the outline goes in this time, and a moment after it began to the sign begins to draw itself (ms).
const RING_GOES: f64 = 190.0;
const SIGN_BEGINS: f64 = 70.0;
const SIGN_DRAWN: f64 = SIGN_BEGINS + initial::DRAWS as f64 * 1000.0;

/// What is made of an app, by its name; when (ms) that was drawn last. The app is on this phone by now, and since when its outline is closed.
struct Making {
    title: String,
    is: Made,
    at: f64,
    there: bool,
    closed: Option<f64>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stands {
    Nowhere,
    /// The card over the tiles.
    Over,
    /// A tile among them.
    Among,
}

thread_local! {
    /// Where it stands on Home: under the card the tiles stand lower (bento.rs `grid_y`). Kept apart
    /// from Home's state because every tile's place is read from it (Home draws on one thread).
    static STANDS: Cell<Stands> = const { Cell::new(Stands::Nowhere) };
    static MADE: RefCell<Option<Making>> = const { RefCell::new(None) };
}
#[cfg(test)]
thread_local! {
    pub static EDGE: Cell<bool> = const { Cell::new(false) };
}

fn edge_speaks() -> bool {
    #[cfg(test)]
    if EDGE.with(Cell::get) {
        return true;
    }
    crate::the_edge_speaks()
}

/// The card over the tiles is there.
pub fn shown() -> bool {
    STANDS.with(Cell::get) == Stands::Over
}
/// It is a tile among the others.
pub fn among() -> bool {
    STANDS.with(Cell::get) == Stands::Among
}

/// Home is told of the build (or that there is none): true when that moved the tiles.
pub fn show(build: Option<&Build>) -> bool {
    let now = match build {
        None => Stands::Nowhere,
        Some(_) if edge_speaks() => Stands::Among,
        Some(_) => Stands::Over,
    };
    STANDS.with(|s| s.replace(now)) != now
}

/// How far the tiles stand lower while the tile is there: its height and Home's gap.
pub fn room() -> f32 {
    if shown() { HEIGHT + layout::SEAM } else { 0.0 }
}

/// The tile's box at rest, its top where the tiles would begin without it.
pub fn rest(top: f32) -> Rect {
    fp::bounds(layout::MARGIN, top, fp::tokens::device::HANDSET.width - 2.0 * layout::MARGIN, HEIGHT)
}

/// The picture of the look's choice (`buildIcon`): the marker films `build` and `plant`.
pub fn picture() -> &'static str {
    if fp::look().settings.is("buildIcon", "plant") { "plant" } else { "build" }
}

/// The picture's frame `ms` after the tile appeared: as the design plays `<fp-dots playing>`
/// (marks::at), the picture at rest for an interval, the drawing once, then its film for as long
/// as the build goes on; still on its rest picture while its Mac is away, and with reduced motion.
pub fn frame(build: &Build, ms: f64) -> usize {
    if among() {
        return made_frame(ms);
    }
    let Some((fps, count, from, _)) = marks::film(picture()) else { return 0 };
    if !build.moving() || count < 2 || fp::look().settings.is("reduce", "on") {
        return 0;
    }
    marks::at(picture(), fps, count, from, true, ms, false).0
}

/// How often (ms) what is made wants to be drawn now: with every picture of the panel while something flies, more seldom
/// while it only lives. None: it stands.
fn every() -> Option<f64> {
    MADE.with_borrow(|m| match m {
        Some(m) if m.closed.is_some() => Some(PANEL),
        Some(m) => m.is.moves().every().map(|ms| (ms as f64).max(PANEL)),
        None => made::moving().then_some(PANEL),
    })
}
/// Which picture of it there is at `ms`, and how long until the next one.
pub fn made_frame(ms: f64) -> usize {
    every().map_or(0, |every| (ms / every) as usize)
}
pub fn made_next(ms: f64) -> Option<f64> {
    every().map(|every| (every - ms.rem_euclid(every)).max(0.5))
}

/// How long (ms) until the picture shows another frame than it does `ms` after the tile
/// appeared; None when it stands still.
pub fn next(build: &Build, ms: f64) -> Option<f64> {
    if among() {
        return made_next(ms);
    }
    let (fps, count, from, _) = marks::film(picture())?;
    if !build.moving() || count < 2 || fp::look().settings.is("reduce", "on") {
        return None;
    }
    marks::at(picture(), fps, count, from, true, ms, false).1.map(|ms| ms.max(0.5))
}

/// Where the picture is drawn in the tile whose box is `r`, `dims` its columns and rows where it is a tile among the others
/// (with a little air for the pen's round caps).
pub fn picture_area(r: Rect, dims: Option<(usize, usize)>) -> Rect {
    if let Some(dims) = dims {
        let ((sx, sy, sign), ((cx, cy), side)) = (place(r, dims), stands_at(r, dims));
        let half = side / 2.0 + AIR;
        return fp::bounds(cx - half, cy - half, 2.0 * half, 2.0 * half).union(fp::bounds(sx - AIR, sy - AIR, sign + 2.0 * AIR, sign + 2.0 * AIR));
    }
    let (x, y, side) = PICTURE;
    Rect::new(r.x0 + fp::px(x) - 4, r.y0 + fp::px(y) - 4, r.x0 + fp::px(x + side) + 4, r.y0 + fp::px(y + side) + 4)
}

/// The tile, its box at `r`, within `visible`; `ms` since it appeared (its picture's frame).
pub fn draw(canvas: &mut Canvas, f: &Typography, build: &Build, r: Rect, visible: Rect, pressed: bool, ms: f64) {
    let previous = canvas.clip();
    let clip = previous.intersect(visible).intersect(r);
    if clip.is_empty() {
        return;
    }
    canvas.set_clip(clip);
    canvas.round_rect(r, fp::look().corner.tile * fp::SCALE, if pressed { PRESSED } else { BLACK });
    let (x0, y0) = (r.x0 as f32 / fp::SCALE, r.y0 as f32 / fp::SCALE);
    let width = r.width() as f32 / fp::SCALE;
    let (px, py, side) = PICTURE;
    marks::draw(canvas, picture(), frame(build, ms), (x0 + px) * fp::SCALE, (y0 + py) * fp::SCALE, side * fp::SCALE, WHITE);
    // two lines of 20 in the middle of the tile's 84
    let words = fp::Style { size: 14.0, line: 20.0, tracking_em: -0.112 / 14.0, ..fp::t().body };
    let room = width - WORDS_X - WORDS_RIGHT;
    let top = y0 + (HEIGHT - 2.0 * words.line) / 2.0;
    f.label(canvas, words, &f.fit(words, &build.heading(), room), x0 + WORDS_X, top, WHITE);
    let says = if build.moving() { SAYS } else { STILL };
    f.label(canvas, words, &f.fit(words, &build.says(), room), x0 + WORDS_X, top + words.line, says);
    if let Some(share) = build.filled() {
        let line = fp::bounds(x0 + LINE_IN, y0 + HEIGHT - LINE_UP - LINE, width - 2.0 * LINE_IN, LINE);
        let radius = (LINE / 2.0).min(2.0) * fp::SCALE;
        canvas.round_rect(line, radius, TRACK);
        let fill = Rect::new(line.x0, line.y0, line.x0 + (line.width() as f32 * share).round() as i32, line.y1);
        canvas.round_rect(fill, radius, WHITE);
    }
    canvas.set_clip(previous);
}

/// Where the sign of an app stands in a tile whose box is `r`, and how large it is (points): as every tile has it (tile.rs).
fn place(r: Rect, dims: (usize, usize)) -> (f32, f32, f32) {
    let (x0, y0, x1, h) = (r.x0 as f32 / fp::SCALE, r.y0 as f32 / fp::SCALE, r.x1 as f32 / fp::SCALE, r.height() as f32 / fp::SCALE);
    let (pad, side) = (crate::tile::pad(), crate::tile::picture_side(dims));
    if dims.1 == 1 {
        return if crate::tile::flat(dims) { (x0 + pad, y0 + fp::snap((h - side) / 2.0), side) } else { (x1 - pad - side, y0 + ((h - side) / 2.0).round(), side) };
    }
    (x0 + pad, y0 + h - pad - side, side)
}

/// What is made for `build` as it is at `ms`: as many pictures further as have passed, and another app's begins anew.
fn made(build: &Build, side: f32, ms: f64, draw: impl FnOnce(&Made)) {
    let far = match (build.share, build.stage) {
        (Some(p), _) => Some(p as f32 / 100.0),
        (None, Stage::Queued) => Some(0.04),
        (None, Stage::Building) => Some(0.3),
        (None, Stage::Ready | Stage::Installing) => Some(0.85),
        // (its Mac is away: as far as it was)
        (None, Stage::Waiting | Stage::Installed) => None,
    };
    MADE.with_borrow_mut(|m| {
        if m.as_ref().is_none_or(|m| m.title != build.title || m.there) {
            let share = far.unwrap_or(0.0);
            let is = if share > BEGUN || !made::moving() { Made::at(What::App, Form::Small, side, share) } else { Made::begins(What::App, Form::Small, side) };
            *m = Some(Making { title: build.title.clone(), is, at: ms, there: false, closed: None });
        }
        let Some(m) = m else { return };
        let far = far.unwrap_or(m.is.far());
        // (built, it waits for a yes, once what is done has come in)
        let goes = build.moving() && (build.stage != Stage::Ready || m.is.far() < far - 0.01);
        m.step(far, if goes { made::Stands::Goes } else { made::Stands::Waits }, ms);
        draw(&m.is);
    });
}
/// (for tests: the top edge says what is built, and a build has a tile of its own)
#[cfg(test)]
pub fn at_the_edge(is: bool) {
    EDGE.with(|e| e.set(is));
}
/// (for tests: the work is done, and has been for `ms`)
#[cfg(test)]
pub fn is_done(now: f64, ms: f64) {
    MADE.with_borrow_mut(|m| if let Some(m) = m {
        (0..=(ms / 20.0) as usize).for_each(|_| m.is.step(1.0, made::Stands::Done, 0.02));
        m.at = now;
    });
}
impl Making {
    fn step(&mut self, share: f32, stands: made::Stands, ms: f64) {
        self.is.step(share, stands, ((ms - self.at) / 1000.0).max(0.0) as f32);
        self.at = ms;
    }
}
/// Where the middle of what is made is, and the box it is drawn in: in a tile it stands where a sign does, under the name and over the foot, as far in as both.
fn stands_at(r: Rect, dims: (usize, usize)) -> ((f32, f32), f32) {
    let (x, y, side) = place(r, dims);
    if dims.1 == 1 {
        return ((x + side / 2.0, y + side / 2.0), GROWS.1);
    }
    let (wide, reach) = if made::flower() { (GROWS.0, made::flower_reaches()) } else { (ROUND.0, (ROUND.1, ROUND.1)) };
    ((fp::snap(x + wide * reach.0), fp::snap(y + side - wide * reach.1)), wide)
}

/// The app of this name is on this phone, and it was made here: the flower is whole in its own tile, and goes for its sign.
pub fn arrives(title: &str) {
    MADE.with_borrow_mut(|m| {
        if let Some(m) = m.as_mut().filter(|m| m.title == title) {
            m.there = true;
        }
    });
}
/// It does so now, in the tile of the app `title`.
pub fn lands(title: &str) -> bool {
    MADE.with_borrow(|m| m.as_ref().is_some_and(|m| m.there && m.title.eq_ignore_ascii_case(title)))
}
/// It is a tile like any other from here on.
pub fn landed() {
    MADE.with_borrow_mut(|m| _ = m.take_if(|m| m.there));
}
/// That tile, its box at `r`, `face` what it shows: the outline closes, a light runs round it, and it goes while the app's sign draws itself. False: that is over.
pub fn draw_lands(canvas: &mut Canvas, f: &Typography, r: Rect, dims: (usize, usize), face: &crate::tile::Face, visible: Rect, ms: f64) -> bool {
    let ink = crate::tile::picture_ink(face.lead, face.pressed);
    let (mut px, mut py, wide) = place(r, dims);
    if !crate::tile::bar(dims) {
        // (where its sign stands in every tile)
        fp::initial::called(face.picture, face.label);
        let (dx, dy) = crate::tile::stands(face.picture, dims, wide, r.height() as f32 / fp::SCALE);
        (px, py) = (r.x0 as f32 / fp::SCALE + dx, r.y0 as f32 / fp::SCALE + dy);
    }
    let goes_on = MADE.with_borrow_mut(|m| {
        let Some(m) = m.as_mut() else { return false };
        m.step(1.0, made::Stands::Done, ms);
        m.is.moves() != Moves::Still || made::moving() && ms - *m.closed.get_or_insert(ms) < SIGN_DRAWN
    });
    if !goes_on {
        landed();
        return false;
    }
    crate::tile::draw_moved(canvas, f, r, dims, &crate::tile::Face { bare: true, ..*face }, visible, false);
    canvas.set_clip(visible.intersect(r));
    MADE.with_borrow(|m| {
        let Some(m) = m else { return };
        let ((cx, cy), side) = stands_at(r, dims);
        let over = m.closed.map_or(0.0, |at| ms - at);
        m.is.draw_faint(canvas, cx, cy, side, ink, 1.0 - (over / RING_GOES).min(1.0) as f32);
        if m.closed.is_some() {
            initial::draws_itself(canvas, &initial::of_app(face.picture, face.label), px, py, wide, ((over - SIGN_BEGINS) / 1000.0) as f32, ink);
        }
    });
    canvas.set_clip(visible);
    true
}

/// It as a tile among the others, its box at `r`, `dims` its columns and rows, within `visible`; `ms` since it appeared.
#[allow(clippy::too_many_arguments)]
pub fn draw_among(canvas: &mut Canvas, f: &Typography, build: &Build, r: Rect, dims: (usize, usize), visible: Rect, pressed: bool, index: bool, ms: f64) {
    let bar = crate::tile::bar(dims);
    let (_, soft) = crate::tile::tones(false, pressed);
    let (x1, y0, h) = (r.x1 as f32 / fp::SCALE, r.y0 as f32 / fp::SCALE, r.height() as f32 / fp::SCALE);
    let words = fp::t().caption;
    let share = build.share.filter(|_| build.moving()).map(|p| format!("{p}%")).unwrap_or_default();
    let share_w = f.width(words, &share);
    // its name, as every tile has it, with an end where it is too long
    let style = if index { fp::t().readout_sm } else { fp::t().heading };
    let (x, _, side) = place(r, dims);
    let room = r.width() as f32 / fp::SCALE - 2.0 * crate::tile::pad() - if bar { side + 8.0 + share_w + 8.0 } else { 0.0 };
    let name = f.fit(style, &build.title, room);
    let face = crate::tile::Face { label: &name, picture: "", frame: 0, live: None, pressed, lead: false, running: false, new_install: false, index, bare: true };
    crate::tile::draw_moved(canvas, f, r, dims, &face, visible, false);
    canvas.set_clip(visible.intersect(r));
    let ink = crate::tile::picture_ink(false, pressed);
    let ((cx, cy), ring) = stands_at(r, dims);
    made(build, ring, ms, |m| m.draw(canvas, cx, cy, ring, ink));
    if !share.is_empty() {
        let (right, top) = if bar { (x - 8.0, y0 + (h - words.line) / 2.0) } else { (x1 - SHARE_IN, y0 + h - SHARE_IN - words.line) };
        crate::tile::rigid_label(canvas, f, words.into(), &share, right - share_w, top, r.y0, soft);
    }
    canvas.set_clip(visible);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// It takes the place a new app comes in, behind Missions; the others stand one place on, and Home reaches one tile
    /// further. `HOME_MAKING=dir`: pictures of it, light, dark and as a list, and of its tile as the work goes on, for a look by eye.
    #[test]
    fn it_has_its_place_among_the_tiles() {
        let _look = violet::faceplate::look::hold_worn();
        EDGE.with(|e| e.set(true));
        for (name, pairs) in [("light", vec![("appearance", "light")]), ("dark", vec![("appearance", "dark")]), ("list", vec![("appearance", "light"), ("home", "index")])] {
            violet::faceplate::look::wear(violet::faceplate::look::settings_from(&[vec![("form", "studio"), ("theme", "studio")], pairs].concat()));
            let mut home = crate::bento::Home::new();
            home.index = name == "list";
            let mut s = crate::pull::tests::state();
            s.apps = crate::carrysim::apps();
            s.apps.insert(0, crate::ui::App { name: "missions".into(), title: "Missions".into() });
            home.arrange(&s.apps);
            let (before, reach) = (home.tile_rect(1).unwrap(), home.max_scroll());
            assert_eq!(home.tile_rect(crate::ui::BUILD), None);
            s.build = Some(Build { title: "Tea timer".into(), stage: Stage::Building, share: Some(37) });
            assert!(show(s.build.as_ref()));
            home.arrange(&s.apps);
            assert_eq!(home.tile_rect(crate::ui::BUILD), Some(before), "{name}: in the place behind Missions");
            assert!(home.tile_rect(1) != Some(before) && home.max_scroll() >= reach);
            let (x, y) = ((before.x0 + before.x1) / 2, (before.y0 + before.y1) / 2);
            assert_eq!(home.hit_with(&s, x, y), Some(crate::ui::BUILD));
            if let Ok(dir) = std::env::var("HOME_MAKING") {
                let (mut cv, fonts) = (Canvas::new(violet::W, violet::H), violet::Fonts::load());
                let all = cv.bounds();
                let save = |cv: &Canvas, r: Rect, name: &str| {
                    let mut out = format!("P6\n{} {}\n255\n", r.width(), r.height()).into_bytes();
                    out.extend((r.y0..r.y1).flat_map(|y| (r.x0..r.x1).map(move |x| cv.get(x, y))).flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, p as u8]));
                    std::fs::write(format!("{dir}/{name}.ppm"), out).unwrap();
                };
                MADE.with(|m| *m.borrow_mut() = None);
                for (n, share) in [0, 6, 16, 30, 48, 68, 90].into_iter().enumerate() {
                    s.build = Some(Build { title: "Bigger drops".into(), stage: Stage::Building, share: Some(share) });
                    for _ in 0..if n == 0 { 60 } else { 260 } {
                        home.motion_ms += PANEL;
                        home.draw(&mut cv, &fonts, &s, if n == 0 { all } else { before });
                    }
                    save(&cv, before, &format!("tile-{name}-{n}"));
                    if share == 48 {
                        save(&cv, all, name);
                    }
                }
                let index = name == "list";
                let face = crate::tile::Face { label: "Bigger drops", picture: "bigger-drops", frame: 0, live: None, pressed: false, lead: false, running: false, new_install: false, index, bare: false };
                crate::tile::draw_moved(&mut cv, &home.fonts, before, if index { (4, 1) } else { (2, 2) }, &face, all, false);
                save(&cv, before, &format!("tile-{name}-7"));
            }
            assert!(show(None));
        }
        EDGE.with(|e| e.set(false));
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
    }

    /// (25 December) Among the tiles it is a tile: her ring closes to an outline as far as the work is and never stands still, the per cent beside
    /// it, all of it in the tile, light as dark, as a row too; and nothing of it is drawn where Home does not draw it anew.
    #[test]
    fn among_the_tiles_her_ring_closes_as_far_as_it_is() {
        let _look = violet::faceplate::look::hold_worn();
        EDGE.with(|e| e.set(true));
        let f = Typography::load();
        for appearance in ["light", "dark"] {
            violet::faceplate::look::wear(violet::faceplate::look::settings_from(&[("form", "studio"), ("theme", "studio"), ("appearance", appearance)]));
            for (dims, r) in [((2, 2), Rect::new(24, 80, 356, 412)), ((4, 1), Rect::new(24, 80, 696, 160))] {
                let at = |share: u8, stage: Stage, ms: f64| {
                    let b = Build { title: "Tea timer that rings twice".into(), stage, share: Some(share) };
                    assert!(show(Some(&b)) || among());
                    let mut c = Canvas::new(720, 480);
                    c.fill(c.bounds(), 0xFF12_3456);
                    let all = c.bounds();
                    draw_among(&mut c, &f, &b, r, dims, all, false, dims.1 == 1, ms);
                    c
                };
                MADE.with(|m| *m.borrow_mut() = None);
                let area = picture_area(r, Some(dims));
                // (how much of it is line by now: as dark as that is)
                let ink = crate::tile::picture_ink(false, false) & 0xff;
                let line = |c: &Canvas| (area.y0..area.y1).flat_map(|y| (area.x0..area.x1).map(move |x| (x, y))).filter(|&(x, y)| (c.px[y as usize * 720 + x as usize] & 0xff).abs_diff(ink) < 50).count();
                let mut last = at(5, Stage::Building, 0.0);
                let first = line(&last);
                let mut far = 0;
                for k in 1..900 {
                    let next = at(if k < 60 { 5 } else { 90 }, Stage::Building, PANEL * k as f64);
                    // what changed from one picture to the next is where Home draws anew
                    for (i, (a, b)) in next.px.iter().zip(last.px.iter()).enumerate() {
                        if a != b && !area.contains((i % 720) as i32, (i / 720) as i32) {
                            far += usize::from(k != 60);
                        }
                    }
                    last = next;
                }
                assert_eq!(far, 0, "{appearance} {dims:?}: all that moves is where Home draws it anew");
                assert!(line(&last) > first + 200, "{appearance} {dims:?}: nine tenths of it are there: {first} and then {}", line(&last));
                if let Ok(dir) = std::env::var("HOME_MAKING") {
                    let mut out = format!("P6\n720 480\n255\n").into_bytes();
                    out.extend(last.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
                    std::fs::write(format!("{dir}/making-{appearance}-{}.ppm", dims.0), out).unwrap();
                }
                let later = at(90, Stage::Building, PANEL * 899.0 + 400.0);
                assert!(later.px.iter().zip(last.px.iter()).any(|(a, b)| a != b), "it never stands still");
                assert!(next(&Build { title: "Tea timer that rings twice".into(), stage: Stage::Building, share: Some(90) }, 0.0).is_some_and(|ms| ms <= 40.0));
                for y in 0..480 {
                    for x in 0..720 {
                        if !r.contains(x, y) {
                            assert_eq!(later.px[y as usize * 720 + x as usize], 0xFF12_3456, "nothing beside the tile at {x},{y}");
                        }
                    }
                }
            }
        }
        assert!(show(None) && !among());
        EDGE.with(|e| e.set(false));
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
    }

    /// (27 December) The app is there: its own tile stands where it was made, its outline closes and makes room for its sign, which draws itself, whether that is its letter or a sign of its own,
    /// as a tile and in a row. Only that place is drawn, and within two seconds and a half it is a tile like any other. `HOME_MAKING=dir`: its film.
    #[test]
    fn its_outline_closes_and_its_sign_draws_itself() {
        let _look = violet::faceplate::look::hold_worn();
        EDGE.with(|e| e.set(true));
        let fonts = violet::Fonts::load();
        for (kind, sign, index) in [("letter", "", false), ("sign", "music", false), ("row", "", true), ("row-sign", "music", true)] {
            let look = [("form", "studio"), ("theme", "studio"), ("appearance", "light"), ("home", if index { "index" } else { "grid" })];
            violet::faceplate::look::wear(violet::faceplate::look::settings_from(&look));
            MADE.with(|m| *m.borrow_mut() = None);
            let mut home = crate::bento::Home::new();
            home.index = index;
            let mut s = crate::pull::tests::state();
            s.apps = crate::carrysim::apps().into_iter().filter(|a| a.name != "music").collect();
            s.apps.insert(0, crate::ui::App { name: "missions".into(), title: "Missions".into() });
            let making = Build { title: "Tea timer".into(), stage: Stage::Installing, share: Some(88) };
            s.build = Some(making.clone());
            assert!(show(s.build.as_ref()));
            home.arrange(&s.apps);
            let place = home.tile_rect(crate::ui::BUILD).unwrap();
            let mut cv = Canvas::new(violet::W, violet::H);
            let all = cv.bounds();
            for k in 0..200 {
                home.motion_ms = PANEL * k as f64;
                home.draw(&mut cv, &fonts, &s, all);
            }
            // it is installed: the build is gone, and the app has its tile
            arrives(&making.title);
            s.build = None;
            assert!(show(None));
            s.apps.insert(1, crate::ui::App { name: if sign.is_empty() { "tea-timer".into() } else { sign.into() }, title: "Tea timer".into() });
            home.arrange(&s.apps);
            assert_eq!(home.tile_rect(1), Some(place), "{kind}: it has the place it was made in");
            let dims = home.cell(1).map(|c| (c.width, c.height)).unwrap();
            let area = picture_area(place, Some(dims));
            let ink = |cv: &Canvas| (area.y0..area.y1).flat_map(|y| (area.x0..area.x1).map(move |x| (x, y))).map(|(x, y)| 0xff - i64::from(cv.get(x, y) & 0xff)).sum::<i64>() - 0x0f * i64::from(area.width() * area.height());
            let before = ink(&cv);
            home.draw(&mut cv, &fonts, &s, all);
            let (mut least, mut last, mut n) = (i64::MAX, 200, 0);
            while lands("Tea timer") {
                n += 1;
                assert!(n < 150, "{kind}: it is over within two seconds and a half");
                let was = home.motion_ms;
                let next = home.next_film(&s, was).expect("it goes on by itself");
                assert!(next < 17.0);
                home.motion_ms = was + PANEL;
                if let Some(r) = home.changed_picture(&s, 1, was) {
                    // (its sign stands under its name, and so a little beside where the outline stood)
                    assert!(r.union(area) == r && place.union(r) == place, "{kind}: {r:?} in {place:?}");
                    home.draw(&mut cv, &fonts, &s, r);
                    last = n;
                }
                least = least.min(ink(&cv));
                if n % 6 == 0 {
                    if let Ok(dir) = std::env::var("HOME_MAKING") {
                        let mut out = format!("P6\n{} {}\n255\n", place.width(), place.height()).into_bytes();
                        out.extend((place.y0..place.y1).flat_map(|y| (place.x0..place.x1).map(move |x| (x, y))).map(|(x, y)| cv.get(x, y)).flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, p as u8]));
                        std::fs::write(format!("{dir}/film-{kind}-{:02}.ppm", n / 6), out).unwrap();
                    }
                }
            }
            assert!(n > 20 && last == n, "{kind}: it comes to rest by itself: {n} pictures, the last drawn {last}");
            // (for a moment the outline has all but gone and the sign has only begun)
            assert!(least > before / 12, "{kind}: there is always something: {least} of {before}");
            // and what stands there is the tile as it is on every other day
            let mut own = Canvas::new(violet::W, violet::H);
            home.draw(&mut own, &fonts, &s, all);
            let other = (place.y0..place.y1).flat_map(|y| (place.x0..place.x1).map(move |x| (x, y))).filter(|&(x, y)| (cv.get(x, y) & 0xff).abs_diff(own.get(x, y) & 0xff) > 2).count();
            assert_eq!(other, 0, "{kind}: nothing of it is left over");
        }
        EDGE.with(|e| e.set(false));
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
    }

    /// Her ring stands where the sign of an app does: it begins under the first letter of the name, and ends as far over the foot of the tile as that is in from its side.
    #[test]
    fn the_outline_stands_where_a_sign_does() {
        let _look = violet::faceplate::look::hold_worn();
        EDGE.with(|e| e.set(true));
        violet::faceplate::look::wear(violet::faceplate::look::settings_from(&[("form", "studio"), ("theme", "studio"), ("appearance", "light")]));
        let f = Typography::load();
        let (dims, r) = ((2, 2), Rect::new(24, 80, 356, 412));
        let build = Build { title: "Tea timer".into(), stage: Stage::Installing, share: Some(100) };
        assert!(show(Some(&build)));
        MADE.with(|m| *m.borrow_mut() = None);
        let mut is = Canvas::new(400, 440);
        let all = is.bounds();
        draw_among(&mut is, &f, &build, r, dims, all, false, false, 0.0);
        let area = picture_area(r, Some(dims));
        let seen: Vec<(i32, i32)> = (area.y0..area.y1).flat_map(|y| (area.x0..area.x1).map(move |x| (x, y))).filter(|&(x, y)| is.get(x, y) & 0xff < 0x90).collect();
        let (left, foot) = (seen.iter().map(|p| p.0).min().unwrap(), seen.iter().map(|p| p.1 + 1).max().unwrap());
        let pad = fp::px(crate::tile::pad());
        assert!((left - r.x0 - pad).abs() <= 2 && (r.y1 - foot - pad).abs() <= 2, "{} in, {} over the foot (px)", left - r.x0, r.y1 - foot);
        assert!(show(None));
        EDGE.with(|e| e.set(false));
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
    }
    use violet::faceplate::building::Stage;

    /// owner-building-ring.json: the tile 12, 40, 336 × 84; the tiles from 128.
    #[test]
    fn the_tile_stands_first_and_the_tiles_under_it() {
        assert_eq!(rest(40.0), fp::bounds(12.0, 40.0, 336.0, 84.0));
        let _ = show(None);
        assert_eq!(room(), 0.0);
        let b = Build { title: "Rounds".into(), stage: Stage::Queued, share: None };
        assert!(show(Some(&b)));
        assert!(!show(Some(&b)), "told again, nothing moves");
        assert_eq!(40.0 + room(), 128.0);
        assert!(show(None));
        assert_eq!(room(), 0.0);
    }

    #[test]
    fn the_picture_draws_itself_once_then_turns_and_stands_still_while_its_mac_is_away() {
        let going = Build { title: "Rounds".into(), stage: Stage::Building, share: None };
        let waiting = Build { title: "Rounds".into(), stage: Stage::Waiting, share: None };
        let Some((fps, count, from, turns)) = marks::film("build") else { panic!("marks.bin has build") };
        assert!(turns && count > from && from > 1);
        let at = |k: f64| (k + 0.5) * 1000.0 / fps;
        // (as dots.js plays it: the picture at rest for an interval, then the drawing, then the film)
        assert_eq!(frame(&going, at(0.0)), 0);
        assert_eq!(frame(&going, at(1.0)), 1);
        assert_eq!(frame(&going, at((from - 1) as f64)), from - 1);
        assert_eq!(frame(&going, at(from as f64)), from);
        assert_eq!(frame(&going, at((count - 1) as f64)), count - 1);
        // round and round: after the film it starts again where the drawing ended
        assert_eq!(frame(&going, at(count as f64)), from);
        assert_ne!(frame(&going, at(3.0)), frame(&going, at(4.0)));
        assert_eq!(frame(&waiting, at(5.0)), 0);
        assert_eq!(next(&waiting, 100.0), None);
        assert!(next(&going, 0.0).is_some_and(|ms| ms > 0.0 && ms <= 1000.0 / fps));
        assert!(marks::film("plant").is_some_and(|(_, n, _, turns)| turns && n > 2));
    }
}
