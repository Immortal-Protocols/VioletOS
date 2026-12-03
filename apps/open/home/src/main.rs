//! Home: installed applications, search, and the voice agent on the Faceplate tile grid.
mod bento;
mod carry;
#[cfg(test)]
mod carrysim;
mod clock;
mod edit;
mod foot;
mod games;
mod glide;
mod land;
mod press;
mod pull;
mod sheet;
mod still;
mod tile;
mod tremble;
mod ui;

use std::sync::mpsc;
use std::time::{Duration, Instant};

use clock::Glance;
use violet::{
    device::{KEY_DOWN, KEY_POWER, TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP},
    Canvas, Fonts, Rect, Screen,
};

struct Drag {
    start_x: i32,
    start_y: i32,
    began: Instant,
    tile: Option<usize>,
    grab_offset: Option<(i32, i32)>,
    exchanged: Option<(Instant, usize, i32, i32)>,
    start_scroll: f32,
    search_pull: Option<f32>,
    search_pull_blocked: bool,
    /// the finger's samples by the touch's own time, for the speed it lets go with
    trail: carry::Trail,
    /// where the finger is now (device px)
    at: (i32, i32),
    moved: bool,
}

/// The touch's own time of an event (µs), as the Scroller reads it.
fn stamp(e: &violet::Event) -> u64 {
    violet::faceplate::scroll::stamp(e.t_us, Instant::now())
}

/// The carried tile's middle is well inside another tile (its inner 60 %) and the last
/// exchange has settled (280 ms, or the tile has moved on by 28): the two change places and
/// every other tile glides to where it now stands on edit mode's curve (os/shell.js › carry:
/// `state.order = ids; save(); glide(relayout)`); the carried one is drawn apart over them.
#[allow(clippy::too_many_arguments)]
fn exchange(home: &mut bento::Home, s: &mut ui::State, d: &mut Drag, grab: (i32, i32), fonts: &Fonts, stage: &mut glide::Stage, gliding: &mut Option<glide::Glide>, flat: &mut Option<glide::Still>, was_flat: &mut Option<glide::Still>, now: Instant) {
    let Some(i) = d.tile.filter(|&i| i < s.apps.len()) else { return };
    let Some(tile) = home.tile_rect(i) else { return };
    let cx = d.at.0 - grab.0 + tile.width() / 2;
    let cy = d.at.1 - grab.1 + tile.height() / 2;
    let target = (0..s.apps.len()).filter(|&n| n != i).find(|&n| {
        let r = home.tile_rect(n).unwrap();
        cx >= r.x0 + r.width() / 5 && cx <= r.x1 - r.width() / 5 && cy >= r.y0 + r.height() / 5 && cy <= r.y1 - r.height() / 5
    });
    let Some(to) = target.filter(|&n| d.exchanged.is_none_or(|(at, undo, x, y)| {
        now.saturating_duration_since(at) >= Duration::from_millis(280) && (n != undo || ((cx - x) as f32).hypot((cy - y) as f32) >= violet::faceplate::SCALE * 28.)
    })) else { return };
    d.exchanged = Some((now, i, cx, cy));
    let from = gliding.as_ref().map_or_else(|| home.rects(&s.apps), |g| g.rects(home, s, now));
    let item = s.apps.remove(i);
    s.apps.insert(to, item);
    d.tile = Some(to);
    home.layout.order = s.apps.iter().map(|a| a.name.clone()).collect();
    home.arrange(&s.apps);
    let tiles = Rect::new(0, violet::faceplate::px(bento::FIELD_Y), violet::W as i32, violet::H as i32);
    let still = flat.take().or_else(|| was_flat.take());
    *gliding = Some(glide::Glide::start(home, s, fonts, stage, tiles, from, None, still, gliding.take(), now));
    // the others make room
    violet::haptic("tick");
}

/// Home scrolled by `shift` device px (positive: the tiles went up) under a carried tile: edit
/// mode's still picture is moved with it and only the strip that comes into view is drawn.
fn shift_still(st: &mut glide::Still, shift: i32, home: &mut bento::Home, s: &ui::State, fonts: &Fonts, tiles: Rect) {
    let c = &mut st.canvas;
    let w = c.w;
    let (y0, y1) = (tiles.y0 as usize, tiles.y1 as usize);
    let n = shift.unsigned_abs() as usize;
    let strip = if n >= y1 - y0 {
        tiles
    } else if shift > 0 {
        c.px.copy_within((y0 + n) * w..y1 * w, y0 * w);
        Rect::new(0, tiles.y1 - n as i32, tiles.x1, tiles.y1)
    } else {
        c.px.copy_within(y0 * w..(y1 - n) * w, (y0 + n) * w);
        Rect::new(0, tiles.y0, tiles.x1, tiles.y0 + n as i32)
    };
    home.still = true;
    c.set_clip(strip);
    home.draw(c, fonts, s, strip);
    c.reset_clip();
    home.still = false;
    st.rects = home.rects(&s.apps);
}

/// The tile drawn apart has come down where it belongs (or has to be put there now): it goes
/// back into edit mode's still picture, or into the glide under way.
#[allow(clippy::too_many_arguments)]
fn fold_carry(cr: carry::Carry, home: &mut bento::Home, s: &ui::State, gliding: &mut Option<glide::Glide>, flat: &mut Option<glide::Still>, stage: &mut glide::Stage, tiles: Rect) {
    home.apart.retain(|n| *n != cr.name);
    let name = cr.name.clone();
    let Some(i) = s.apps.iter().position(|a| a.name == name) else { return };
    let Some(cell) = home.tile_rect(i) else { return };
    let (mut sprite, grown) = cr.into_canvases();
    if let Some(c) = grown {
        stage.keep(c);
    }
    if (sprite.w as i32, sprite.h as i32) != (cell.width(), cell.height()) {
        stage.keep(sprite);
        match glide::draw_alone_in(home, s, i, stage.canvas(cell.width().max(1) as usize, cell.height().max(1) as usize)) {
            Some(sp) => sprite = sp,
            None => {
                drop_still(flat, stage);
                return;
            }
        }
    }
    if let Some(g) = gliding.as_mut() {
        g.adopt(&name, sprite);
    } else if let Some(st) = flat.as_mut() {
        glide::blit(&mut st.canvas, &sprite, cell.x0, cell.y0, tiles);
        st.rects.insert(name, cell);
        stage.keep(sprite);
    }
}

/// Tile `i`, standing at `cell`, is picked up: its pixels, taken from edit mode's still
/// picture where it stands in it (a tile cut off by the glass's edge is drawn on its own), and
/// its place in the still picture left as ground: the others tremble on under it. Only a still
/// picture that does not have it where it stands is given up (drawn anew on the next frame).
/// While the tiles glide its pixels are the glide's own (it stops drawing it: it is apart).
#[allow(clippy::too_many_arguments)]
fn lift(home: &bento::Home, s: &ui::State, flat: &mut Option<glide::Still>, gliding: &mut Option<glide::Glide>, stage: &mut glide::Stage, i: usize, cell: Rect, tiles: Rect) -> Option<Canvas> {
    let name = &s.apps.get(i)?.name;
    let alone = |stage: &mut glide::Stage| glide::draw_alone_in(home, s, i, stage.canvas(cell.width().max(1) as usize, cell.height().max(1) as usize));
    if let Some(sprite) = gliding.as_mut().and_then(|g| g.take_sprite(name, cell)) {
        return Some(sprite);
    }
    let Some(st) = flat.as_mut().filter(|st| st.rects.get(name) == Some(&cell)) else {
        drop_still(flat, stage);
        return alone(stage);
    };
    let sprite = if tiles.intersect(cell) == cell { Some(glide::cut(stage, &st.canvas, cell)) } else { alone(stage) };
    match sprite {
        // (taken out of the still picture only when it is carried: a tile that could not be
        // drawn apart is not, and must not go missing from the picture)
        Some(_) => st.canvas.fill(cell.intersect(tiles), violet::faceplate::g().chassis),
        None => drop_still(flat, stage),
    }
    sprite
}

/// Edit mode's still picture is given up (drawn anew on the next frame): its canvas is kept
/// for that (a new one is fresh memory, written page by page).
fn drop_still(flat: &mut Option<glide::Still>, stage: &mut glide::Stage) {
    if let Some(st) = flat.take() {
        stage.keep_screen(st.canvas);
    }
}

/// The tile carried (or coming down) is not drawn apart any more, nor put anywhere: what it
/// stood in is drawn anew.
fn drop_carry(carry: &mut Option<carry::Carry>, home: &mut bento::Home, flat: &mut Option<glide::Still>, stage: &mut glide::Stage) {
    if let Some(cr) = carry.take() {
        home.apart.retain(|n| *n != cr.name);
    }
    drop_still(flat, stage);
}

/// Edit mode begins: `c` holds Home at rest (but in `redo`, drawn at rest here: a tile pressed
/// or taking its landing); edit mode's marks are laid over it (still.rs) and its tiles' part is
/// edit mode's still picture. `home.editing` is set.
fn enter_edit(c: &mut Canvas, home: &mut bento::Home, s: &ui::State, fonts: &Fonts, stage: &mut glide::Stage, redo: &[Rect], tiles: Rect) -> glide::Still {
    unblur(c);
    c.reset_clip();
    home.editing = false;
    home.still = true;
    for &r in redo {
        home.draw(c, fonts, s, r);
    }
    home.still = false;
    let all = c.bounds();
    still::mark(c, home, s, fonts, all);
    let mut canvas = stage.screen();
    canvas.copy_rows(c, tiles.y0, tiles.y1);
    glide::Still { canvas, rects: home.rects(&s.apps) }
}

/// Every tile of Home stands in `still` where it stands now (as far as it is in sight), and
/// nothing else is in it.
fn still_fits(still: &glide::Still, home: &bento::Home, s: &ui::State, tiles: Rect) -> bool {
    let shown = |r: &Rect| r.touches(tiles);
    s.apps.iter().enumerate().all(|(i, a)| home.tile_rect(i).is_none_or(|r| !shown(&r) || still.rects.get(&a.name) == Some(&r)))
        && still.rects.iter().all(|(name, r)| !shown(r) || s.apps.iter().any(|a| a.name == *name))
}

/// Edit mode ends (Done): Home at rest made from its still picture (still.rs: the marks taken
/// away); Home drawn whole was 50 ms on the phone. `home.editing` is cleared.
fn leave_edit(c: &mut Canvas, home: &mut bento::Home, s: &ui::State, fonts: &Fonts, still: &glide::Still, tiles: Rect) {
    unblur(c);
    c.reset_clip();
    c.copy_rows(&still.canvas, tiles.y0, tiles.y1);
    let all = c.bounds();
    still::unmark(c, home, s, fonts, all);
    // the rows above the tiles' part, under the glass once Home has scrolled: edit mode's
    // frames lay only the tiles' part, so tiles that changed places there without Home
    // scrolling still stood where they were (a strip of the screen's width, a few rows tall)
    if home.scroll > 0.0 && tiles.y0 > 0 {
        let band = Rect::new(0, 0, c.w as i32, tiles.y0);
        home.still = true;
        home.draw(c, fonts, s, band);
        home.still = false;
        c.reset_clip();
    }
}

/// Each tile's width and height (device px), for the canvases edit mode wants.
fn tile_sizes(home: &bento::Home, s: &ui::State) -> Vec<(usize, usize)> {
    (0..s.apps.len()).filter_map(|i| home.tile_rect(i)).map(|r| (r.width().max(0) as usize, r.height().max(0) as usize)).collect()
}

use violet::CITIES;

/// Home's top edge, the glass (round 26; round 27: never faded in, its height follows the
/// scrolling, `violet::faceplate::soft`). Home draws into the screen's own surface, so the
/// sharp rows under the edge are kept here. The glass is drawn anew only when what lies under
/// it has changed (Home scrolled, a part drawn there, the edge grown or the tone chosen anew):
/// at rest the strip on the surface is kept.
struct Edge {
    glass: violet::faceplate::soft::Glass,
    /// the sharp rows under the edge (its whole height)
    clean: Vec<u32>,
    /// the rows of the surface that hold the glass now (0: none)
    rows: usize,
    /// the scroll and the tone the glass on the surface was drawn for
    drawn: (f32, Option<u32>),
}

thread_local! {
    static EDGE: std::cell::RefCell<Edge> = std::cell::RefCell::new(Edge { glass: violet::faceplate::soft::Glass::new(), clean: Vec::new(), rows: 0, drawn: (0.0, None) });
}

/// How far Home has scrolled under its top edge, when the glass is there: always on Home (in
/// edit mode too), not while search or the power sheet stands over it. At rest nothing but
/// the ground lies under the status bar, and the glass of a flat ground is the ground.
fn edge_scroll(home: &bento::Home, s: &ui::State) -> Option<f32> {
    if home.searching || s.sheet.is_some() || home.scroll <= 0.0 {
        None
    } else {
        Some(home.scroll)
    }
}

/// The ground's tone over the glass with frost (`topEdge`); anything else is glass.
fn edge_tint() -> Option<u32> {
    let look = violet::faceplate::look();
    tint_of(&look.settings, look.ground.chassis)
}

/// `topEdge` read by name: frost lays the ground's tone (`chassis`), glass and anything else
/// nothing.
fn tint_of(settings: &violet::faceplate::look::Settings, chassis: u32) -> Option<u32> {
    settings.is("topEdge", "frost").then_some(chassis)
}

/// The sharp rows back on the screen's surface, before anything reads or moves them.
fn unblur(c: &mut Canvas) {
    EDGE.with(|e| {
        let mut e = e.borrow_mut();
        if e.rows > 0 {
            let n = e.rows * c.w;
            c.px[..n].copy_from_slice(&e.clean[..n]);
            e.rows = 0;
        }
    });
}

/// Present `r`, with the glass over the top as Home has it now.
fn show(c: &mut Canvas, screen: &mut Screen, r: Rect, home: &bento::Home, s: &ui::State) {
    let r = glaze(c, r, home, s);
    screen.show(c, r);
}

/// The glass over the top as Home has it now, laid over `c` where what is under it changed
/// with `r`: what is to be presented.
fn glaze(c: &mut Canvas, r: Rect, home: &bento::Home, s: &ui::State) -> Rect {
    use violet::faceplate::soft;
    let scroll = edge_scroll(home, s);
    let w = c.w;
    EDGE.with(|e| {
        let e = &mut *e.borrow_mut();
        let need = scroll.map_or(0, soft::rows_at);
        let band = need.max(e.rows);
        if band == 0 {
            return r;
        }
        let tint = scroll.and_then(|_| edge_tint());
        let key = (scroll.unwrap_or(-1.0), tint);
        let fresh = r.intersect(Rect::new(0, 0, w as i32, band as i32));
        if fresh.is_empty() && need == e.rows && key == e.drawn {
            return r;
        }
        // the sharp strip: what was drawn since is sharp on the surface, and so is every row
        // the glass did not cover; the others are the kept ones
        e.clean.resize(soft::rows() * w, 0);
        for y in 0..band {
            let at = y * w;
            if y >= e.rows {
                e.clean[at..at + w].copy_from_slice(&c.px[at..at + w]);
            } else if (fresh.y0..fresh.y1).contains(&(y as i32)) {
                let (x0, x1) = (at + fresh.x0 as usize, at + fresh.x1 as usize);
                e.clean[x0..x1].copy_from_slice(&c.px[x0..x1]);
            }
        }
        if let Some(scroll) = scroll {
            e.glass.draw(&e.clean[..need * w], &mut c.px[..need * w], w, scroll, tint);
        }
        if e.rows > need {
            c.px[need * w..e.rows * w].copy_from_slice(&e.clean[need * w..e.rows * w]);
        }
        e.rows = need;
        e.drawn = key;
        r.union(Rect::new(0, 0, w as i32, band as i32))
    })
}

/// Keys from the keyboard while Home searches: letters narrow what is found; the black key
/// opens the first result, or asks the agent when nothing matches.
/// The tiles moved from `was` to `home.scroll`: what is on screen is moved with them and only
/// the strip that comes into view (and the mark at the foot, which stays) is drawn anew.
/// Drawing every tile for every frame took most of a frame on the phone.
fn scroll_tiles(c: &mut Canvas, home: &bento::Home, s: &ui::State, fonts: &Fonts, screen: &mut Screen, was: f32, whole: bool) {
    // the tiles run to the top of the glass, under the band and the soft edge
    let r = Rect::new(0, 0, violet::W as i32, violet::H as i32);
    unblur(c);
    let shift = violet::faceplate::px(home.scroll) - violet::faceplate::px(was);
    if whole || shift.abs() >= r.height() / 2 || home.editing {
        home.draw(c, fonts, s, r);
    } else if shift != 0 {
        let w = c.w;
        let (y0, y1) = (r.y0 as usize, r.y1 as usize);
        let n = shift.unsigned_abs() as usize;
        if shift > 0 {
            c.px.copy_within((y0 + n) * w..y1 * w, y0 * w);
        } else {
            c.px.copy_within(y0 * w..(y1 - n) * w, (y0 + n) * w);
        }
        let strip = if shift > 0 { Rect::new(0, r.y1 - n as i32, r.x1, r.y1) } else { Rect::new(0, r.y0, r.x1, r.y0 + n as i32) };
        let foot = Rect::new(0, r.y1 - violet::faceplate::px(violet::faceplate::tokens::gesture::EDGE_WIDTH + 4.), r.x1, r.y1);
        for part in [strip, foot] {
            c.set_clip(part);
            home.draw(c, fonts, s, part);
        }
        c.set_clip(c.bounds());
    } else {
        return;
    }
    show(c, screen, r, home, s);
}

/// The window the tiles scroll in (logical).
fn grid_view() -> f32 {
    violet::H as f32 / violet::faceplate::SCALE - bento::FIELD_Y
}

/// While the pull still moves (search opening, the keyboard rising) what was typed is drawn into
/// the pull's own picture, which its next frame shows where it is on its way: true then.
fn typed(home: &mut bento::Home, s: &ui::State, keys: Vec<violet::keyboard::Key>, c: &mut Canvas, fonts: &Fonts, screen: &mut Screen, pull: Option<&mut pull::Pull>) -> bool {
    let mut changed = false;
    for key in keys {
        if key == violet::keyboard::Key::Go {
            if let Some(i) = home.first_result(&s.apps) {
                if !edit::open_suggestion(&s.apps[i]) {
                    let _ = violet::sys(&format!("open {}", s.apps[i].path()));
                }
            } else if !home.query.trim().is_empty() {
                let _ = open_agent_draft(&home.query);
            }
        } else {
            changed |= home.keyboard.press(key, &mut home.query, 256);
        }
    }
    // what was typed changes the field and what is found; a held key only the keyboard and
    // the letter that stands above the finger
    let top = if changed { violet::faceplate::px(bento::FIELD_Y) } else { violet::keyboard::TOP - violet::faceplate::px(64.0) };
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

fn open_agent_draft(request: &str) -> std::io::Result<()> {
    violet::faceplate::write_agent_draft(request)?;
    if violet::sys("open /apps/agent") != "ok" {
        return Err(std::io::Error::other("Couldn’t open Agent"));
    }
    Ok(())
}

/// A tile that went into the bin is taken off Home now, if its movement has not done it yet
/// (edit mode ends, a tile is picked up, Home is shown anew), and the key at the foot is at
/// rest.
fn bin_now(home: &mut bento::Home, s: &mut ui::State, installed: &[ui::App], visit: usize, swallow: &mut Option<glide::Swallow>, stage: &mut glide::Stage) {
    if let Some(sw) = swallow.take() {
        // (its canvas kept for the next tile picked up)
        stage.keep(sw.sprite);
        if !sw.closed {
            // (a game goes back to being only in the Arcade: edit.rs `take_off`)
            home.layout.take_off(&sw.id);
            if let Err(err) = home.layout.save() {
                println!("home: layout save: {err}")
            }
            s.apps = home.layout.visible(installed, visit);
        }
    }
    home.gone = None;
    home.foot.reset();
    home.arrange(&s.apps);
}

/// A tile is taken hold of while another still goes into the bin: that one is gone now. If the
/// gap it leaves had not begun to close (it is taken off Home here), the others close it from
/// where they stand, on edit mode's curve, as they would have a moment later; one closing
/// already goes on. (They were drawn whole in their new places, 50 ms on the phone, and
/// jumped there.) `held`: the tile the finger came down on; its index now.
#[allow(clippy::too_many_arguments)]
fn bin_before_pick(home: &mut bento::Home, s: &mut ui::State, installed: &[ui::App], visit: usize, swallow: &mut Option<glide::Swallow>, gliding: &mut Option<glide::Glide>, flat: &mut Option<glide::Still>, was_flat: &mut Option<glide::Still>, stage: &mut glide::Stage, fonts: &Fonts, tiles: Rect, held: Option<String>, now: Instant) -> Option<usize> {
    let closed = swallow.as_ref().is_none_or(|sw| sw.closed);
    let from = gliding.as_ref().map_or_else(|| home.rects(&s.apps), |g| g.rects(home, s, now));
    bin_now(home, s, installed, visit, swallow, stage);
    if !closed {
        let still = flat.take().or_else(|| was_flat.take());
        *gliding = Some(glide::Glide::start(home, s, fonts, stage, tiles, from, None, still, gliding.take(), now));
    }
    held.and_then(|n| s.apps.iter().position(|a| a.name == n))
}

fn send_agent_cmd(seq: &mut u32, cmd: &str) {
    *seq = seq.wrapping_add(1);
    let _ = violet::sys(&format!("set agent.cmd {}:{cmd}", *seq));
}

fn main() {
    let mut screen = Screen::open().expect("no screen");
    let events = violet::events().expect("no events");
    let fonts = Fonts::load();
    let mut c = screen.canvas();
    let mut art = ui::Art::new();
    let mut s = ui::State {
        now: None,
        apps: Vec::new(),
        running: Default::default(),
        pressed: None,
        launch_error: None,
        notice: None,
        can_lock: false,
        shield: Default::default(),
        wifi: ui::WifiStatus::Loading,
        battery: -1,
        charging: false,
        listening: false,
        agent: Default::default(),
        anim_tick: 0,
        row_scroll: [0; ui::CATEGORY_COUNT],
        sheet: None,
    };
    let mut drag: Option<Drag> = None;
    let mut home = bento::Home::new();
    let mut pull: Option<pull::Pull> = None;
    // the pull's frames for the log (how many, the first's time and the longest, ms), and when
    // Home is drawn whole again after it (its last frame is already what Home shows)
    let mut pull_meter = (0u32, 0.0f32, 0.0f32);
    let mut redraw_after: Option<Instant> = None;
    // an app chosen from search: search closes first, and the app opens out of its tile on Home
    // a moment later (os/shell.js: `closeSearch(); setTimeout(() => os.open(id), 240)`)
    let mut pending_open: Option<(String, String, usize, Instant)> = None;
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
        let parsed = ui::AgentUi::parse(&ui_val, &line_val, s.shield.linked);
        s.agent = parsed;
    };
    let boot_at = Instant::now();
    let status = move |s: &mut ui::State| {
        s.apps = ui::apps(&std::fs::read_to_string("/apps/.home").unwrap_or_default());
        let st = violet::fields(&violet::sys("status"));
        s.listening = st.get("listening").is_some_and(|v| v == "1");
        let st_batt = st.get("battery").and_then(|v| v.parse::<i32>().ok()).filter(|b| (0..=100).contains(b));
        if let Some(b) = st_batt {
            s.battery = b;
        }
        if !s.agent.active() {
            let pw = violet::fields(&violet::sys("power"));
            if let Some(b) = pw.get("battery").and_then(|v| v.parse::<i32>().ok()).filter(|b| (0..=100).contains(b)) {
                s.battery = b;
            }
            s.charging = pw.get("charge").is_some_and(|v| v == "charging" || v == "full");
        }
        s.running = violet::sys("running").split_whitespace().map(String::from).collect();
        s.notice = latest_notice(&violet::sys("notifications"));
        s.can_lock = violet::fields(&violet::sys("passcode")).get("set").is_some_and(|v| v == "1");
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
        poll_agent(s, true);
    };
    let draw = |c: &mut Canvas, s: &mut ui::State, home: &bento::Home, glance: &Option<Glance>, screen: &mut Screen| {
        s.now = glance.as_ref().and_then(|g| g.now());
        // (search's picture drawn ahead is drawn again only when what it shows changes:
        // pull.rs `results_sig`)
        let all = c.bounds();
        home.draw(c, &fonts, s, all);
        show(c, screen, all, home, s);
    };
    status(&mut s);
    let mut installed=s.apps.clone();
    let mut visit=0usize;
    home.index=violet::faceplate::look().is("home","index");
    s.apps=home.layout.visible(&installed,visit);
    art.prepare(&fonts, &s.apps);
    let (requests, pending) = mpsc::channel::<(bool, ui::State)>();
    let (updates, snapshots) = mpsc::channel();
    std::thread::spawn(move || {
        while let Ok((full, mut state)) = pending.recv() {
            if full { status(&mut state) } else { poll_agent(&mut state, false) }
            if updates.send((full, state)).is_err() { break; }
        }
    });
    let mut polling = false;
    home.arrange(&s.apps);
    refresh();
    draw(&mut c, &mut s, &home, &glance, &mut screen);
    println!("home: ready");
    let mut online = false;
    let mut last_fetch = Instant::now();
    let mut last_status = Instant::now();
    let mut last_agent = Instant::now();
    let mut shown_tick = None;
    let mut focused = true;
    const DISPLAY_PERIOD: Duration = Duration::from_micros(16_667);
    let mut tremble = Instant::now();
    let mut next_pull_draw = Instant::now();
    let mut pull_needs_draw = false;
    let mut deferred_event = None;
    let mut on_keys = false;
    // A finger that came down in the bottom edge while searching: where, and whether it has
    // already closed the search (os/shell.js: the edge goes back to Home's tiles).
    let mut edge: Option<(i32, i32, bool)> = None;
    let mut last_sound = Instant::now();
    // edit mode: Home drawn once without the tremble, turned tile by tile each frame; the
    // last one is kept a while after something happened (a glide takes its tiles from it)
    let mut flat: Option<glide::Still> = None;
    let mut was_flat: Option<glide::Still> = None;
    // edit mode's one movement (glide.rs): tiles going to new places and sizes; a tile going
    // into the bin
    let mut stage = glide::Stage::default();
    // its canvases are made ahead while Home is at rest (not after memory ran low, until Home
    // is shown anew)
    let mut ahead = true;
    let mut gliding: Option<glide::Glide> = None;
    let mut swallow: Option<glide::Swallow> = None;
    // frames, the time drawing them, the first and the last: for the log
    let mut tremble_meter = (0u32, Duration::ZERO, Instant::now(), Instant::now());
    // the tiles' physics: thrown, and past the foot it gives and comes back (the top is the
    // way to search, so the tiles stop there)
    let mut grid = violet::faceplate::scroll::Scroller::new(grid_view(), 0.0).hard_start(true);
    // frames of a coast, its first and last, the longest gap
    let mut coast = (0u32, Instant::now(), Instant::now(), Duration::ZERO);
    // an application that has just landed in its tile: the tile giving way and coming back
    let mut landing: Option<land::Landing> = None;
    // a tile pressed, going down and coming back on the press spring (press.rs)
    let mut press: Option<press::Press> = None;
    // edit mode's tile carried, or coming down where it belongs (carry.rs)
    let mut carry: Option<carry::Carry> = None;
    // tiles let go before it and still coming down where they belong, each on its own springs
    // (os/shell.js: every cell has its own `back`); drawn under the one carried
    let mut settling: Vec<carry::Carry> = Vec::new();
    // Home as it stood when the power sheet came, sharp: the sheet's frames are laid over it
    let mut sheet_under: Option<Canvas> = None;
    let mut sheet_drawn = Instant::now();
    // Home under the key at the foot while the key goes down after edit mode, without it
    let mut foot_under: Option<Canvas> = None;
    // a tile let go into the bin: whether its lid has been felt landing yet
    let mut clacked = true;
    loop {
        // (the key at the foot comes up with edit mode and goes down after it)
        home.foot.show(home.editing);
        let timeout = if focused && pull.is_some() && (pull_needs_draw || pull.as_ref().is_some_and(|p| p.gliding() && !p.held())) {
            next_pull_draw.saturating_duration_since(Instant::now())
        } else if focused && (grid.moving() || home.editing || home.foot.key_moving()) {
            // a throw, or edit mode (its tremble, a carried tile, the key at the foot), or that
            // key going down after it: a frame for every frame of the panel
            violet::frame::due()
        } else if focused && (landing.is_some() || press.as_ref().is_some_and(|p| p.moving()) || s.sheet.as_ref().is_some_and(|sh| sh.moving())) {
            // the tile an application landed in, a tile pressed: a frame for every frame of the
            // panel
            violet::frame::due()
        } else if focused && s.agent.animating() {
            Duration::from_millis(125)
        } else if focused && (s.agent.active() || s.wifi == ui::WifiStatus::Loading) {
            Duration::from_millis(140)
        } else if focused {
            DISPLAY_PERIOD
        } else {
            Duration::from_secs(1)
        };
        let timeout = home.keyboard.next_tick().filter(|_| home.searching).map_or(timeout, |at| timeout.min(at.saturating_duration_since(Instant::now())));
        // Paint the latest finger position. Keep the release, next press or
        // lifecycle event in order, even when several moves arrive during a draw.
        let mut event = deferred_event.take().map_or_else(|| events.recv_timeout(timeout), Ok);
        // something may change what Home shows: edit mode's still picture is drawn anew (the
        // last one is kept for a glide to take its tiles from). In edit mode only for Home
        // shown anew or its applications changed: what a finger changes there (a tile carried,
        // places exchanged, a size) is moved or glided from the still picture itself, never
        // drawn whole again under the finger, and a key (the power key's sheet is laid over
        // Home as it stands; the side sensor under the thumb holding the phone) changes nothing
        // of it (each was Home drawn whole, 50 ms on the phone).
        let lifecycle = matches!(&event, Ok(e) if e.kind == violet::device::LIFECYCLE);
        if event.is_ok() && (!home.editing || lifecycle) {
            if let Some(f) = flat.take() {
                was_flat = Some(f);
            }
        }
        // Home shown anew while a tile still takes its landing: it is whole at once (a finger
        // on the glass lets it finish; it ends when the tiles move under the finger)
        if matches!(&event, Ok(e) if e.focus_gained()) {
            if let Some(l) = landing.take() {
                home.draw(&mut c, &fonts, &s, l.rect);
                show(&mut c, &mut screen, l.rect, &home, &s);
            }
        }
        if matches!(&event, Ok(e) if e.kind == TOUCH_MOVE) && drag.as_ref().is_some_and(|d| d.moved) {
            while let Ok(next) = events.try_recv() {
                if next.kind != TOUCH_MOVE {
                    deferred_event = Some(next);
                    break;
                }
                event = Ok(next);
            }
        }
        match event {
            Ok(e) if e.focus_gained() => {
                focused = true;
                ahead = true;
                pull = None;
                println!("home: shown");
                s.pressed = None;
                drag = None;
                s.launch_error = None;
                last_status = Instant::now() - Duration::from_secs(2);
                home.searching = false;
                home.query.clear();
                visit=visit.wrapping_add(1);
                violet::faceplate::refresh();
                home.index=violet::faceplate::look().is("home","index");
                on_keys = false;
                home.editing=violet::sys("get home.edit")=="on";
                if home.editing{let _=violet::sys("set home.edit off");}
                let dismiss="/tmp/.faceplate-suggestion.dismiss";
                if let Ok(id) = std::fs::read_to_string(dismiss) {
                    let _ = std::fs::remove_file(dismiss);
                    if matches!(id.as_str(),"weather"|"browser"|"camera"|"messages"|"calendar") {
                        home.layout.hidden.insert(format!("{}{id}",edit::SUGGEST));
                        if let Err(err)=home.layout.save(){println!("home: layout save: {err}")}
                    }
                }
                // the games their owner put on Home in the Arcade (or took off) since
                home.layout.games=games::read();
                let restore=violet::sys("get home.restore");
                if home.layout.hidden.remove(&restore){if let Err(err)=home.layout.save(){println!("home: layout save: {err}")}}
                if !matches!(restore.trim(),""|"empty"|"-") && !restore.starts_with("error"){let _=violet::sys("set home.restore -");}
                s.apps=home.layout.visible(&installed,visit);
                home.lifted=None;home.over_remove=false;
                gliding = None;
                carry = None;
                settling.clear();
                home.apart.clear();
                press = None;
                home.foot.place(home.editing);
                bin_now(&mut home, &mut s, &installed, visit, &mut swallow, &mut stage);
                home.arrange(&s.apps);
                let open_request = violet::faceplate::OPEN_REQUEST;
                if let Ok(name) = std::fs::read_to_string(open_request) {
                    if std::fs::remove_file(open_request).is_ok() {
                        let catalog = std::fs::read_to_string("/apps/.home").unwrap_or_default();
                        let listed = catalog.lines().filter_map(|line| line.split_once('\t')).any(|(id, _)| id == name);
                        if (listed || name == "agent") && name != "home" && !name.is_empty()
                            && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')) {
                            if violet::sys(&format!("open /apps/{name}")) == "ok" { continue; }
                            s.launch_error = Some(format!("Couldn’t open {name}"));
                        }
                    }
                }
                if home.editing && s.sheet.is_none() {
                    // Home shown in edit mode (from Settings): Home at rest drawn whole once and
                    // edit mode's still picture made from it (it was drawn whole again on the
                    // next frame)
                    s.now = glance.as_ref().and_then(|g| g.now());
                    unblur(&mut c);
                    home.editing = false;
                    home.still = true;
                    let all = c.bounds();
                    home.draw(&mut c, &fonts, &s, all);
                    home.still = false;
                    drop_still(&mut flat, &mut stage);
                    drop_still(&mut was_flat, &mut stage);
                    let tiles = Rect::new(0, violet::faceplate::px(bento::FIELD_Y), violet::W as i32, violet::H as i32);
                    flat = Some(enter_edit(&mut c, &mut home, &s, &fonts, &mut stage, &[], tiles));
                    home.draw_done(&mut c);
                    show(&mut c, &mut screen, all, &home, &s);
                } else {
                    draw(&mut c, &mut s, &home, &glance, &mut screen);
                }
                if last_fetch.elapsed() > Duration::from_secs(120) || glance.as_ref().is_some_and(|g| g.city != city()) {
                    last_fetch = Instant::now();
                    refresh();
                }
            }
            Ok(e) if e.kind == violet::device::LIFECYCLE && e.value == violet::device::FOCUS_LOST => {
                focused = false;
                pull = None;
                drag = None;
                s.sheet = None;
                sheet_under = None;
                landing = None;
                press = None;
                // something came in front: the runtime is told where every tile stands now, so
                // that whatever it is goes back into its own tile as Home shows it (land.rs)
                land::publish(&home, &s);
            }
            // memory is low and Home is behind: the canvases made ahead for edit mode are let
            // go (made again, one a frame, once Home is at rest in front)
            Ok(e) if e.low_memory() => {
                if !home.editing {
                    drop_still(&mut flat, &mut stage);
                    drop_still(&mut was_flat, &mut stage);
                    stage = glide::Stage::default();
                    ahead = false;
                }
            }
            // an application closing has landed in its tile (the runtime's frame): the tile
            // gives way under it and comes back (land.rs)
            Ok(e) if e.kind == violet::device::LIFECYCLE && e.value == land::LANDED => {
                if focused && !home.editing && !home.searching && s.sheet.is_none() && drag.is_none() && pull.is_none() {
                    landing = land::Landing::start(&home, &s, e.x, e.y, e.code, e.t_us);
                    if let Some(l) = landing.as_mut() {
                        let r = l.rect;
                        l.frame(&mut c, Instant::now());
                        show(&mut c, &mut screen, r, &home, &s);
                    }
                }
            }
            Ok(e) if e.kind == KEY_DOWN && e.code == KEY_POWER => {
                println!("home: power sheet");
                drag = None;
                pull = None;
                let now = Instant::now();
                match s.sheet.as_mut() {
                    // on its way down: up again from where it is
                    Some(sh) => sh.reopen(now),
                    None => {
                        // (a pressed tile lets go first: Home as it stands, sharp, under the sheet)
                        if let Some(r) = s.pressed.take().and_then(|i| home.tile_rect(i)) {
                            home.draw(&mut c, &fonts, &s, r);
                        }
                        // (and a tile still taking its landing, or coming back from a press, is
                        // whole: nothing draws over the sheet's frames, and Home under it is
                        // Home at rest)
                        for r in landing.take().map(|l| l.rect).into_iter().chain(press.take().map(|p| p.rect)) {
                            home.draw(&mut c, &fonts, &s, r);
                        }
                        unblur(&mut c);
                        let mut under = sheet_under.take().filter(|u| u.w == c.w && u.h == c.h).unwrap_or_else(|| Canvas::new(c.w, c.h));
                        under.copy_rows(&c, 0, c.h as i32);
                        sheet_under = Some(under);
                        s.sheet = Some(sheet::Sheet::rising(now));
                    }
                }
                press = None;
                sheet_drawn = now - DISPLAY_PERIOD;
                // a tile carried in edit mode is let go where it is: it comes down in its place
                // (the finger's touch is the sheet's from here on)
                if let Some((id, _, _)) = home.lifted.take() {
                    home.over_remove = false;
                    home.foot.hover(false, now);
                    if let Err(err) = home.layout.save() { println!("home: layout save: {err}") }
                    match (carry.as_mut().filter(|cr| cr.name == id), s.apps.iter().position(|a| a.name == id).and_then(|i| home.tile_rect(i))) {
                        (Some(cr), Some(cell)) => cr.land(cell, (0.0, 0.0), now),
                        _ => drop_carry(&mut carry, &mut home, &mut flat, &mut stage),
                    }
                }
            }
            Ok(e) if e.kind == TOUCH_DOWN && s.sheet.is_some() => {
                // (on its way up or down a touch on the sheet does nothing)
                let now = Instant::now();
                if s.sheet.as_ref().is_some_and(|sh| !sh.moving() && !sh.closing && !sh.going) {
                    let hit = sheet::sheet_hit(e.x, e.y);
                    if let Some(sh) = s.sheet.as_mut() {
                        if hit.is_none() && !sheet::CARD.contains(e.x, e.y) {
                            // a touch beside it: it goes down
                            sh.close(now);
                            sheet_drawn = now - DISPLAY_PERIOD;
                        } else {
                            sh.pressed = hit;
                        }
                    }
                    // a key pressed: the card alone, over Home as it was
                    if let (Some(sh), Some(under)) = (s.sheet.as_ref().filter(|sh| !sh.closing), sheet_under.as_ref()) {
                        sheet::frame(&mut c, under, &fonts, sh, sheet::CARD);
                        show(&mut c, &mut screen, sheet::CARD, &home, &s);
                    }
                }
            }
            Ok(e) if e.kind == TOUCH_UP && s.sheet.is_some() => {
                let now = Instant::now();
                match s.sheet.as_mut().and_then(|sheet| sheet.pressed.take()) {
                    Some(sheet::SheetHit::Off) => {
                        s.sheet = Some(sheet::Sheet { pressed: None, going: true, ..Default::default() });
                        draw(&mut c, &mut s, &home, &glance, &mut screen);
                        println!("home: powering off");
                        let answer = violet::sys("power off");
                        println!("home: power off -> {answer}");
                        if answer != "ok" {
                            s.sheet = None;
                            sheet_under = None;
                            s.launch_error = Some("Couldn’t power off".into());
                            draw(&mut c, &mut s, &home, &glance, &mut screen);
                        }
                    }
                    Some(sheet::SheetHit::Cancel) => {
                        if let Some(sh) = s.sheet.as_mut() {
                            sh.close(now);
                        }
                        sheet_drawn = now - DISPLAY_PERIOD;
                    }
                    None => {}
                }
                // (a key let go: the card alone again, its key in its own tone)
                if let (Some(sh), Some(under)) = (s.sheet.as_ref().filter(|sh| !sh.moving() && !sh.going), sheet_under.as_ref()) {
                    sheet::frame(&mut c, under, &fonts, sh, sheet::CARD);
                    show(&mut c, &mut screen, sheet::CARD, &home, &s);
                }
            }
            // Searching, a swipe up from the bottom edge closes the search and goes back to the
            // tiles, as a tap beside the field does. A tap there, or a slide sideways or down,
            // is the keyboard's (space, 123, search are in that strip), from where it began.
            Ok(e) if e.kind == TOUCH_DOWN && home.searching && e.y >= violet::H as i32 - violet::faceplate::px(34.0) => {
                edge = Some((e.x, e.y, false));
            }
            Ok(e) if edge.is_some() && e.kind != TOUCH_DOWN => {
                let Some((ox, oy, closed)) = edge else { continue };
                if closed {
                    if e.kind == TOUCH_UP {
                        edge = None;
                    }
                    continue;
                }
                let (dx, dy) = (e.x - ox, e.y - oy);
                let slop = violet::faceplate::px(violet::faceplate::tokens::gesture::SLOP);
                if -dy > slop && -dy > dx.abs() {
                    home.query.clear();
                    let p = pull.get_or_insert_with(|| pull::Pull::begin(&mut home, &s, &fonts, &c));
                    p.settle(false, 0.);
                    home.searching = false;
                    edge = if e.kind == TOUCH_UP { None } else { Some((ox, oy, true)) };
                    continue;
                }
                if e.kind == TOUCH_MOVE && dx * dx + dy * dy < slop * slop {
                    continue;
                }
                edge = None;
                on_keys = e.kind != TOUCH_UP;
                let kb = pull.as_ref().map_or(0, |p| p.kb_shift());
                let mut keys = home.keyboard.touch(TOUCH_DOWN, ox, oy - kb, &home.query.clone());
                keys.extend(home.keyboard.touch(e.kind, e.x, e.y - kb, &home.query.clone()));
                pull_needs_draw |= typed(&mut home, &s, keys, &mut c, &fonts, &mut screen, pull.as_mut());
            }
            Ok(e) if e.kind == TOUCH_DOWN => {
                // (the keyboard still rising with search is touched where it is drawn)
                let kb = pull.as_ref().map_or(0, |p| p.kb_shift());
                if home.searching && e.y >= violet::keyboard::TOP + kb {
                    // a touch that begins on the keyboard is the keyboard's until it lifts
                    on_keys = true;
                    let keys = home.keyboard.touch(TOUCH_DOWN, e.x, e.y - kb, &home.query.clone());
                    pull_needs_draw |= typed(&mut home, &s, keys, &mut c, &fonts, &mut screen, pull.as_mut());
                    continue;
                }
                // tiles still moving are caught where they are: that touch presses nothing
                let now = Instant::now();
                grid.resize(grid_view(), home.max_scroll());
                if !grid.moving() {
                    grid.set(home.scroll);
                }
                let caught = !home.searching && !home.editing
                    && grid.down(e.y as f32 / violet::faceplate::SCALE, violet::faceplate::scroll::stamp(e.t_us, now), now);
                if caught {
                    home.scroll = grid.offset().max(0.0);
                }
                let mut tile = home.hit(&s.apps, e.x, e.y).filter(|&i| i < s.apps.len());
                // (a tile coming down where it belongs is taken where it is drawn)
                // (the last one let go lies over the others, so it is the one found first)
                let on = |cr: &carry::Carry| home.editing && cr.landing() && cr.drawn.is_some_and(|r| r.contains(e.x, e.y));
                if let Some(cr) = carry.as_ref().filter(|cr| on(cr)) {
                    tile = s.apps.iter().position(|a| a.name == cr.name);
                } else if let Some(cr) = settling.iter().rev().find(|cr| on(cr)) {
                    tile = s.apps.iter().position(|a| a.name == cr.name);
                }
                drag = Some(Drag { began:Instant::now(), grab_offset:None, exchanged:None, tile, start_x: e.x, start_y: e.y, start_scroll: home.scroll, search_pull: None,
                    search_pull_blocked: home.searching || home.scroll > 0. || caught,
                    trail: carry::Trail::new(e.x, e.y, stamp(&e)), at: (e.x, e.y), moved: caught });
                // (search still opening or closing: the touch presses nothing, as a touch that
                // catches a coasting list; drawing the tile pressed at rest over the moving frame
                // was a flash)
                if home.editing || caught || pull.is_some() {s.pressed=None;continue;}
                s.pressed = home.hit(&s.apps, e.x, e.y);
                if let Some(i) = s.pressed.filter(|&i| i < s.apps.len() && !home.searching) {
                    // pressed: the tile goes down on the press spring (press.rs); a tile still
                    // taking its landing hands over its size and the way it is going
                    // (as does the same tile still coming back from a tap a moment ago; another
                    // one still coming back is whole at once, a few hundredths of its size)
                    let again = match press.take() {
                        Some(p) if p.name == s.apps[i].name => Some(p.size()),
                        Some(p) => {
                            home.draw(&mut c, &fonts, &s, p.rect);
                            show(&mut c, &mut screen, p.rect, &home, &s);
                            None
                        }
                        None => None,
                    };
                    let (from, speed) = match landing.take_if(|l| l.name == s.apps[i].name) {
                        Some(l) => {
                            let now = Instant::now();
                            (l.scale(now), l.rate(now))
                        }
                        None => again.unwrap_or((1.0, 0.0)),
                    };
                    press = press::Press::start(&home, &s, i, from, speed);
                    if let Some(p) = press.as_mut() {
                        let r = p.rect;
                        p.frame(&mut c, Instant::now());
                        show(&mut c, &mut screen, r, &home, &s);
                    }
                } else if let Some(r) = s.pressed.and_then(|i| home.tile_rect(i)).filter(|_| !home.searching) {
                    home.draw(&mut c, &fonts, &s, r);
                    show(&mut c, &mut screen, r, &home, &s);
                }
            }
            Ok(e) if e.kind == TOUCH_MOVE && on_keys => {
                let kb = pull.as_ref().map_or(0, |p| p.kb_shift());
                let keys = home.keyboard.touch(TOUCH_MOVE, e.x, e.y - kb, &home.query.clone());
                pull_needs_draw |= typed(&mut home, &s, keys, &mut c, &fonts, &mut screen, pull.as_mut());
            }
            Ok(e) if e.kind == TOUCH_UP && on_keys => {
                on_keys = false;
                let kb = pull.as_ref().map_or(0, |p| p.kb_shift());
                let keys = home.keyboard.touch(TOUCH_UP, e.x, e.y - kb, &home.query.clone());
                pull_needs_draw |= typed(&mut home, &s, keys, &mut c, &fonts, &mut screen, pull.as_mut());
            }
            Ok(e) if e.kind == TOUCH_MOVE => {
                if let Some(d) = &mut drag {
                    let dx = (e.x - d.start_x) as f32 / violet::faceplate::SCALE;
                    let dy = (e.y - d.start_y) as f32 / violet::faceplate::SCALE;
                    d.trail.push(e.x, e.y, stamp(&e));
                    d.at = (e.x, e.y);
                    let mut unpressed: Option<usize> = None;
                    // a press the finger has slid off: it comes back up on its spring if the
                    // tiles stay where they are (below), else it is drawn whole where it stands
                    let mut slid: Option<press::Press> = None;
                    if !d.moved && dx.abs().max(dy.abs()) >= violet::faceplate::tokens::gesture::SLOP {
                        d.moved = true;
                        unpressed = s.pressed.take();
                        // the tiles are about to move under the finger: a tile still taking its
                        // landing is whole now, where it stands (the tiles are moved as they
                        // stand on the screen)
                        if let Some(l) = landing.take() {
                            home.draw(&mut c, &fonts, &s, l.rect);
                            show(&mut c, &mut screen, l.rect, &home, &s);
                        }
                        slid = press.take();
                    }
                    if home.editing {
                        if d.moved && !home.index {
                            if let Some(i)=d.tile.filter(|&i|i<s.apps.len()) {
                                let tiles = Rect::new(0, violet::faceplate::px(bento::FIELD_Y), violet::W as i32, violet::H as i32);
                                if home.lifted.is_none() {
                                    // picked up: a tile still going into the bin is gone now
                                    let mut i = i;
                                    if swallow.is_some() {
                                        // (taking the tile off Home shifts the indices: the finger
                                        // keeps the tile it came down on, by name)
                                        let name = s.apps.get(i).map(|a| a.name.clone());
                                        d.tile = bin_before_pick(&mut home, &mut s, &installed, visit, &mut swallow, &mut gliding, &mut flat, &mut was_flat, &mut stage, &fonts, tiles, name, Instant::now());
                                        let Some(j) = d.tile else { continue };
                                        i = j;
                                    }
                                    home.foot.carry();
                                    // taken hold of (os/shell.js carry onStart)
                                    violet::haptic("press");
                                    let now = Instant::now();
                                    let name = s.apps[i].name.clone();
                                    let Some(cell) = home.tile_rect(i) else { continue };
                                    // (one let go before the last and still coming down is the one
                                    // taken: it is caught as the last one would be)
                                    if carry.as_ref().is_none_or(|cr| cr.name != name) {
                                        if let Some(k) = settling.iter().position(|cr| cr.name == name) {
                                            let cr = settling.remove(k);
                                            if let Some(old) = carry.replace(cr) {
                                                settling.push(old);
                                            }
                                        }
                                    }
                                    if let Some(cr) = carry.as_mut().filter(|cr| cr.name == name) {
                                        // taken again on its way down: where it is now
                                        let (x, y) = cr.top_left(cell);
                                        cr.catch(cell, (e.x - x.round() as i32, e.y - y.round() as i32), now);
                                    } else {
                                        // (another still coming down goes on coming down, under it)
                                        if let Some(old) = carry.take() {
                                            if old.landing() {
                                                settling.push(old);
                                            } else {
                                                fold_carry(old, &mut home, &s, &mut gliding, &mut flat, &mut stage, tiles);
                                            }
                                        }
                                        let Some(sprite) = lift(&home, &s, &mut flat, &mut gliding, &mut stage, i, cell, tiles) else { continue };
                                        // (taken while it still glides to its place: where it is
                                        // drawn now, not where it is going)
                                        let drawn = gliding
                                            .as_ref()
                                            .and_then(|g| g.rects(&home, &s, now).get(&name).copied())
                                            .filter(|r| (r.width(), r.height()) == (cell.width(), cell.height()))
                                            .unwrap_or(cell);
                                        // (held where the finger is as it takes it, past the slop: the
                                        // tile does not jump to the finger, os/shell.js onStart)
                                        let (lw, lh) = carry::lifted_size(sprite.w, sprite.h);
                                        let mut cr = carry::Carry::pick(name.clone(), sprite, (drawn.x0, drawn.y0), (e.x - drawn.x0, e.y - drawn.y0), now);
                                        // (the canvas it is drawn grown in, from those kept)
                                        cr.give_room(stage.canvas(lw, lh));
                                        carry = Some(cr);
                                    }
                                    if !home.is_apart(&name) {
                                        home.apart.push(name);
                                    }
                                }
                                let Some(i) = d.tile.filter(|&i| i < s.apps.len()) else { continue };
                                let Some(cr) = carry.as_mut() else { continue };
                                cr.follow(e.x, e.y);
                                let grab = cr.grab;
                                d.grab_offset = Some(grab);
                                let id=s.apps[i].name.clone();
                                home.lifted=Some((id.clone(),e.x-grab.0,e.y-grab.1));
                                let was_over = home.over_remove && !edit::protected(&id);
                                home.over_remove=bento::Home::over_remove_key(e.x,e.y);
                                // the bin opens under it: felt; and felt when it is taken away again
                                if (home.over_remove && !edit::protected(&id)) != was_over {
                                    violet::haptic(if was_over { "tick" } else { "commit" });
                                }
                                // over the key at the foot the bin comes in, its lid open
                                home.foot.hover(home.over_remove && !edit::protected(&id), Instant::now());
                                if !home.over_remove {
                                    exchange(&mut home, &mut s, d, grab, &fonts, &mut stage, &mut gliding, &mut flat, &mut was_flat, Instant::now());
                                }
                                // (edit mode's frames draw it where the finger is: nothing of Home
                                // is drawn here)
                            }
                        }
                        continue;
                    }
                    // os/shell.js uses vertical slop of ten logical pixels for pull-to-search.
                    const SEARCH_SLOP: f32 = 10.;
                    if d.search_pull.is_none() && !d.search_pull_blocked && dx.hypot(dy) >= SEARCH_SLOP {
                        if dy >= 0. && dy.abs() >= dx.abs() {
                            d.search_pull = Some(dy.min(SEARCH_SLOP));
                        } else {
                            d.search_pull_blocked = true;
                        }
                    }
                    if let Some(slop) = d.search_pull {
                        s.pressed = None;
                        if grid.offset() != home.scroll {
                            grid.set(home.scroll);
                        }
                        let p = pull.get_or_insert_with(|| {
                            if let Some(tile) = home.hit(&s.apps, d.start_x, d.start_y).and_then(|i| home.tile_rect(i)).filter(|_| !home.searching) {
                                home.draw(&mut c, &fonts, &s, tile);
                            }
                            pull::Pull::begin(&mut home, &s, &fonts, &c)
                        });
                        p.follow(dy - slop);
                        pull_needs_draw = true;
                    } else if !home.searching && dy.abs() >= dx.abs() && dy != 0. {
                        let was = home.scroll;
                        // one to one with the finger; past the foot it gives; the top is a stop
                        grid.moved(e.y as f32 / violet::faceplate::SCALE, stamp(&e));
                        home.scroll = grid.offset().max(0.0);
                        // the tile the finger came down on lets go of its press where it stood
                        // (or, slid off sideways first, the press still coming back up on its
                        // spring), then everything moves together (was: the whole of Home
                        // drawn, 53 ms); the tiles are moved as they stand on the glass
                        if home.scroll != was {
                            let redo = unpressed.or_else(|| press.take().and_then(|p| s.apps.iter().position(|a| a.name == p.name)));
                            if let Some(r) = redo.and_then(|i| { let now = home.scroll; home.scroll = was; let r = home.tile_rect(i); home.scroll = now; r }) {
                                let now = home.scroll;
                                home.scroll = was;
                                home.draw(&mut c, &fonts, &s, r);
                                home.scroll = now;
                            }
                        }
                        // reached the top and still pulling down: the same drag becomes the pull to
                        // search, from where the finger is (the owner, 3 December: "when I reach the
                        // top and keep pulling, the home screen should stretch with my finger and
                        // reveal the search bar as part of the same continuous gesture"). A drag
                        // that began scrolled, or caught the tiles coasting, was barred from the
                        // pull and stopped dead at the top.
                        if home.scroll <= 0.0 && was > 0.0 && dy > 0. && d.search_pull.is_none() && !home.editing {
                            // the finger's travel past the top, exactly as the tiles' physics has
                            // it (the slop it took out included): the pull starts there, no jump
                            let past = grid.past_start();
                            d.search_pull = Some(dy - past);
                            d.search_pull_blocked = false;
                            grid.set(0.0);
                            scroll_tiles(&mut c, &home, &s, &fonts, &mut screen, was, false);
                            if pull.is_none() {
                                pull = Some(pull::Pull::begin(&mut home, &s, &fonts, &c));
                            }
                            if let Some(p) = pull.as_mut() {
                                p.follow(past);
                            }
                            pull_needs_draw = true;
                            continue;
                        }
                        scroll_tiles(&mut c, &home, &s, &fonts, &mut screen, was, false);
                    } else {
                        grid.sample(e.y as f32 / violet::faceplate::SCALE, stamp(&e));
                    }
                    // a press the finger slid off without scrolling (sideways): it comes back up
                    if unpressed.is_some() {
                        if let Some(r) = unpressed.and_then(|i| home.tile_rect(i)).filter(|_| d.search_pull.is_none() && home.scroll == d.start_scroll && !home.searching) {
                            match slid.take().filter(|p| p.rect == r) {
                                // (from where it is, with the speed it has: no snap to full size)
                                Some(mut p) => {
                                    p.release(&home, &s);
                                    press = Some(p);
                                }
                                None => {
                                    home.draw(&mut c, &fonts, &s, r);
                                    show(&mut c, &mut screen, r, &home, &s);
                                }
                            }
                        }
                    }
                }
            }
            Ok(e) if e.kind==TOUCH_UP && home.editing =>{
                grid.set(home.scroll);
                let lifted=home.lifted.take();
                let mut d=drag.take();
                let tiles=Rect::new(0,violet::faceplate::px(bento::FIELD_Y),violet::W as i32,violet::H as i32);
                if let Some((id,lx,ly))=lifted {
                    if bento::Home::over_remove_key(e.x,e.y)&&!edit::protected(&id){
                        // into the bin (Round 24): the tile goes small toward the middle of the
                        // key, the lid shuts on it, then the others close up; edit mode's frames
                        // draw all of it (from the size it was carried at)
                        home.foot.drop(Instant::now());
                        violet::haptic("commit");
                        clacked = false;
                        home.over_remove=false;
                        if let Some(i)=s.apps.iter().position(|a|a.name==id) {
                            let r=home.tile_rect(i).unwrap();
                            let sprite = match carry.take().filter(|cr| cr.name == id) {
                                Some(cr) => {
                                    let (sprite, grown) = cr.into_canvases();
                                    if let Some(g) = grown {
                                        stage.keep(g);
                                    }
                                    Some(sprite)
                                }
                                None => glide::draw_alone(&home,&s,i,r.width(),r.height()),
                            };
                            if let Some(sprite)=sprite {
                                let (w, h) = (sprite.w as i32, sprite.h as i32);
                                swallow=Some(glide::Swallow { id:id.clone(), sprite, from:((lx+w/2) as f32,(ly+h/2) as f32), closed:false });
                            }
                        }
                        carry = None;
                        home.apart.retain(|n| *n != id);
                        home.gone=Some(id);
                        // (tiles still gliding to their places go on: the glide leaves out the
                        // one going into the bin; cut off, they were drawn whole in their places,
                        // 50 ms on the phone, and jumped there)
                        s.pressed=None;
                        continue;
                    }
                    home.foot.hover(false, Instant::now());
                    // (and the bin is not left open under the next tile picked up: its first move
                    // would be felt as taken away from it)
                    home.over_remove=false;
                    violet::haptic("commit");
                    if let Err(err)=home.layout.save(){println!("home: layout save: {err}")}
                    // it comes down where it belongs at the speed it was let go (os/shell.js:
                    // `back[0/1].to(0, { velocity })` on the move spring, `.os-land`); edit
                    // mode's frames draw it, nothing is drawn whole here
                    let velocity = d.as_mut().map_or((0.0, 0.0), |d| d.trail.release(e.x, e.y, stamp(&e)));
                    match (carry.as_mut().filter(|cr| cr.name == id), s.apps.iter().position(|a| a.name == id).and_then(|i| home.tile_rect(i))) {
                        (Some(cr), Some(cell)) => {
                            cr.follow(e.x, e.y);
                            cr.land(cell, velocity, Instant::now());
                        }
                        _ => drop_carry(&mut carry, &mut home, &mut flat, &mut stage),
                    }
                    s.pressed=None;
                    continue;
                }else if let Some(d)=d.filter(|d|!d.moved) {
                    if bento::Home::done().contains(e.x,e.y)||d.tile.is_none(){home.editing=false;violet::haptic("tick");}
                    else if !home.index && d.began.elapsed()<Duration::from_millis(violet::faceplate::tokens::gesture::LONG_PRESS as u64){
                        let i=d.tile.unwrap();
                        if home.size_key(i).is_some_and(|r|r.inset(-16).contains(e.x,e.y)&&r.inset(-16).contains(d.start_x,d.start_y)){
                            // another size (Round 24): the tile keeps its place, the others are
                            // pushed down or let up, and all of them glide there (glide.rs)
                            let now=Instant::now();
                            let from=gliding.as_ref().map_or_else(|| home.rects(&s.apps), |g| g.rects(&home,&s,now));
                            let name=s.apps[i].name.clone();
                            let top=home.tile_rect(i).map_or(0,|r|r.y0);
                            let next=home.next_size(i);
                            violet::haptic(violet::faceplate::interactions::resize::KEY);
                            home.resize_in_place(&s.apps,&name,next);
                            if let Err(err)=home.layout.save(){println!("home: layout save: {err}")}
                            s.apps=home.layout.visible(&installed,visit);
                            home.arrange(&s.apps);
                            // if it had to change its row, the screen goes with it: under the
                            // finger it has not moved
                            if let Some(r)=s.apps.iter().position(|a|a.name==name).and_then(|j|home.tile_rect(j)) {
                                if r.y0!=top {
                                    home.scroll=(home.scroll+(r.y0-top) as f32/violet::faceplate::SCALE).clamp(0.0,home.max_scroll());
                                    grid.set(home.scroll);
                                }
                            }
                            let still=flat.take().or_else(|| was_flat.take());
                            gliding=Some(glide::Glide::start(&home,&s,&fonts,&mut stage,tiles,from,Some(name),still,gliding.take(),Instant::now()));
                            s.pressed=None;
                            continue;
                        }
                    }
                }
                // edit mode ended: its still picture as it stands, a glide under way ended at once
                // (its tiles in their places) and the tiles drawn apart put in theirs
                let mut left = None;
                if !home.editing {
                    left = match gliding.take() {
                        Some(g) => {
                            drop_still(&mut flat, &mut stage);
                            g.finish(&mut stage, &home, &s, tiles)
                        }
                        None => flat.take(),
                    };
                    for cr in carry.take().into_iter().chain(settling.drain(..)) {
                        fold_carry(cr, &mut home, &s, &mut None, &mut left, &mut stage, tiles);
                    }
                    home.apart.clear();
                    bin_now(&mut home, &mut s, &installed, visit, &mut swallow, &mut stage);
                }
                home.arrange(&s.apps);s.pressed=None;home.over_remove=false;
                // (still in edit mode nothing has changed: its frames go on; ended, Home at rest
                // is made from the still picture, if every tile stands in it where it stands now
                // (else Home is drawn whole), and the key at the foot goes down over it)
                if !home.editing {
                    let began = Instant::now();
                    match left {
                        Some(st) if still_fits(&st, &home, &s, tiles) => {
                            leave_edit(&mut c, &mut home, &s, &fonts, &st, tiles);
                            stage.keep_screen(st.canvas);
                            // (Home under the key at the foot, as it goes down)
                            let r = bento::Home::foot_sweep();
                            let mut under = foot_under.take().unwrap_or_else(|| stage.screen());
                            under.reset_clip();
                            under.copy_rows(&c, r.y0, r.y1);
                            foot_under = Some(under);
                            if home.foot.shown() {
                                home.draw_done(&mut c);
                            }
                            let all = c.bounds();
                            show(&mut c, &mut screen, all, &home, &s);
                            println!("home: edit mode ended in {:.1} ms", began.elapsed().as_secs_f64() * 1000.0);
                        }
                        other => {
                            if let Some(st) = other {
                                stage.keep_screen(st.canvas);
                            }
                            draw(&mut c,&mut s,&home,&glance,&mut screen);
                            println!("home: edit mode ended in {:.1} ms (Home drawn whole)", began.elapsed().as_secs_f64() * 1000.0);
                        }
                    }
                }
                continue;
            }
            Ok(e) if e.kind == TOUCH_UP => {
                if let Some(d) = drag.as_ref() {
                    // let go: the tiles go on with the finger's speed (not when it pulled search)
                    let now = Instant::now();
                    if d.moved && d.search_pull.is_none() && !home.searching {
                        grid.up(violet::faceplate::scroll::stamp(e.t_us, now), now);
                    } else {
                        grid.set(home.scroll);
                    }
                }
                if let Some(mut d) = drag.take() {
                    if let Some(p) = pull.as_mut().filter(|p| p.target.is_none()) {
                        if d.search_pull.is_some() {
                            // (the speed by the touch's own times: the pull's frames wait for the
                            // panel, so the times the events were handled lag in bunches)
                            p.release(d.trail.release(e.x, e.y, stamp(&e)).1);
                            home.searching = p.target == Some(1.);
                            if !home.searching { home.query.clear(); }
                            continue;
                        }
                        pull = None;
                        s.pressed = home.hit(&s.apps, d.start_x, d.start_y);
                        draw(&mut c,&mut s,&home,&glance,&mut screen);
                    }
                    if d.moved { s.pressed = None; continue; }
                }
                let up = home.hit(&s.apps, e.x, e.y);
                let pressed = s.pressed.take();
                // a pressed tile let go comes back up on the press spring, from where it is,
                // in its own tones at once (press.rs)
                let pressed_name = pressed.and_then(|i| s.apps.get(i)).map(|a| a.name.clone());
                let mut released = false;
                if let Some(p) = press.as_mut().filter(|p| p.down && pressed_name.as_deref() == Some(p.name.as_str())) {
                    p.release(&home, &s);
                    released = true;
                }
                if pressed != up && !released {
                    if let Some(rect) = pressed.and_then(|i| home.tile_rect(i)) {
                        home.draw(&mut c, &fonts, &s, rect);
                        show(&mut c, &mut screen, rect, &home, &s);
                    }
                }
                if home.searching && pressed.is_none() && up.is_none() {
                    home.query.clear();
                    let p = pull.get_or_insert_with(|| pull::Pull::begin(&mut home,&s,&fonts,&c));
                    p.settle(false,0.);
                    home.searching = false;
                    continue;
                }
                if let Some(i) = pressed.filter(|&i| up == Some(i)) {
                    if i == bento::CLEAR {
                        home.query.clear();
                        home.searching = true;
                        draw(&mut c, &mut s, &home, &glance, &mut screen);
                        continue;
                    }
                    if i == bento::SEARCH {
                        if !home.searching {
                            let p = pull.get_or_insert_with(|| pull::Pull::begin(&mut home,&s,&fonts,&c));
                            p.settle(true,0.);
                            home.searching = true;
                            continue;
                        }
                        home.searching = true;
                        draw(&mut c, &mut s, &home, &glance, &mut screen);
                        continue;
                    }
                    if let Some(r) = home.tile_rect(i).filter(|_| !home.searching && !released) {
                        home.draw(&mut c, &fonts, &s, r);
                        show(&mut c, &mut screen, r, &home, &s);
                    }
                    if i == bento::ASK {
                        if open_agent_draft(&home.query).is_err(){ s.launch_error=Some("Couldn’t open Agent".into()); }
                        continue;
                    }
                    if i == ui::LOCK {
                        println!("home: lock -> {}", violet::sys("lock").trim());
                        continue;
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
                        continue;
                    }
                    if i == ui::MIC_END {
                        send_agent_cmd(&mut cmd_seq, "end");
                        s.agent.phase = ui::AgentPhase::Idle;
                        s.agent.line.clear();
                        let r = bento::mic();
                        home.draw(&mut c, &fonts, &s, r);
                        show(&mut c, &mut screen, r, &home, &s);
                        continue;
                    }
                    if i == ui::MIC_OPEN {
                        let _ = violet::sys("open /apps/agent");
                        continue;
                    }
                    let (name, path) = match s.apps.get(i) {
                        Some(a) => (a.name.clone(), a.path()),
                        None => ("settings".to_string(), "/apps/settings".to_string()),
                    };
                    // (os/shell.js open(); the Community tile too, which opens its page in the Store)
                    violet::haptic("press");
                    if s.apps.get(i).is_some_and(edit::open_suggestion){continue;}
                    if home.searching {
                        home.query.clear();
                        let p = pull.get_or_insert_with(|| pull::Pull::begin(&mut home, &s, &fonts, &c));
                        p.settle(false, 0.);
                        home.searching = false;
                        pending_open = Some((name, path, i, Instant::now() + Duration::from_millis(240)));
                        continue;
                    }
                    println!("home: opening {}", name);
                    let origin = home.tile_rect(i).filter(|_| !home.searching);
                    let command = origin.map_or_else(|| format!("open {path}"), |r|
                        format!("open {path} {} {} {} {}", r.x0, r.y0, r.width(), r.height()));
                    let answer = violet::sys(&command);
                    if answer != "ok" {
                        println!("home: open {} -> {}", path, answer);
                        let reason = answer.strip_prefix("error ").unwrap_or(&answer).trim();
                        s.launch_error = Some(format!("Couldn’t open app · {reason}"));
                        draw(&mut c, &mut s, &home, &glance, &mut screen);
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
        if pending_open.as_ref().is_some_and(|o| Instant::now() >= o.3) {
            let (name, path, i, _) = pending_open.take().unwrap();
            println!("home: opening {} (from search)", name);
            let command = home.tile_rect(i).map_or_else(|| format!("open {path}"), |r|
                format!("open {path} {} {} {} {}", r.x0, r.y0, r.width(), r.height()));
            let answer = violet::sys(&command);
            if answer != "ok" {
                println!("home: open {} -> {}", path, answer);
                let reason = answer.strip_prefix("error ").unwrap_or(&answer).trim();
                s.launch_error = Some(format!("Couldn’t open app · {reason}"));
            }
        }
        if focused {
            if let Some(p) = pull.as_mut() {
                let now = Instant::now();
                // (`go` and the keyboard go on closing while a finger holds Home again)
                let settling = p.gliding();
                if now >= next_pull_draw && ((settling && !p.held()) || pull_needs_draw) {
                    next_pull_draw = now + DISPLAY_PERIOD;
                    pull_needs_draw = false;
                    if settling && p.step() {
                        pull = None;
                        // its last frame is what Home draws now (pull_film): Home is drawn whole
                        // again only once all is still (it took a frame and a half at the end
                        // of every pull), and not at all when search came to rest open (its last
                        // frame is search; drawn whole it held the keyboard 70 to 85 ms just as
                        // typing began)
                        if !home.searching {
                            redraw_after = Some(Instant::now() + Duration::from_millis(150));
                        }
                        println!("home: pull {} frames, first {:.1} ms, longest {:.1} ms", pull_meter.0, pull_meter.1, pull_meter.2);
                        pull_meter = (0, 0.0, 0.0);
                    } else {
                        let drawing = Instant::now();
                        p.draw(&mut c, &mut home, &s, &fonts);
                        show(&mut c, &mut screen, pull::area(), &home, &s);
                        let ms = drawing.elapsed().as_secs_f32() * 1000.0;
                        pull_meter.0 += 1;
                        if pull_meter.0 == 1 {
                            pull_meter.1 = ms;
                        }
                        pull_meter.2 = pull_meter.2.max(ms);
                        // one frame for each frame of the panel: wait for the next one to
                        // begin instead of a timer that drifts against it (a timer where
                        // the screen cannot say)
                        if screen.wait_vsync().is_some() {
                            next_pull_draw = Instant::now();
                        }
                    }
                }
                continue;
            }
        }
        pull_needs_draw = false;
        if focused && grid.moving() && drag.is_none() {
            let was = home.scroll;
            grid.step(Instant::now());
            home.scroll = grid.offset().max(0.0);
            scroll_tiles(&mut c, &home, &s, &fonts, &mut screen, was, false);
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
            if focused {
                draw(&mut c, &mut s, &home, &glance, &mut screen);
            }
        }
        if !focused {
            continue;
        }
        // Poll handset services on the worker, away from finger tracking.
        if !home.editing && !home.searching && drag.as_ref().is_some_and(|d| !d.moved && d.tile.is_some() && d.began.elapsed()>=Duration::from_millis(violet::faceplate::tokens::gesture::LONG_PRESS as u64)){
            println!("home: editing");violet::haptic("commit");
            // what was pressed (or taking its landing) is drawn at rest, then edit mode's marks
            // are laid over Home as it stands on the screen: that is its still picture (Home
            // was drawn whole for the screen and again for the still picture, each about 50 ms
            // on the phone); the tiles stand still for this frame and tremble from the next, as
            // they did
            let mut redo: Vec<Rect> = s.pressed.take().and_then(|i| home.tile_rect(i)).into_iter().chain(press.take().map(|p| p.rect)).collect();
            if let Some(l) = landing.take() {
                println!("{}", l.report());
                redo.push(l.rect);
            }
            let tiles = Rect::new(0, violet::faceplate::px(bento::FIELD_Y), violet::W as i32, violet::H as i32);
            if s.sheet.is_none() {
                let began = Instant::now();
                drop_still(&mut flat, &mut stage);
                drop_still(&mut was_flat, &mut stage);
                flat = Some(enter_edit(&mut c, &mut home, &s, &fonts, &mut stage, &redo, tiles));
                home.draw_done(&mut c);
                let all = c.bounds();
                show(&mut c, &mut screen, all, &home, &s);
                tremble = Instant::now();
                println!("home: edit mode began in {:.1} ms", began.elapsed().as_secs_f64() * 1000.0);
            } else {
                home.editing = true;
                draw(&mut c,&mut s,&home,&glance,&mut screen);
            }
        }
        if !home.editing {
            drop_still(&mut flat, &mut stage);
            drop_still(&mut was_flat, &mut stage);
            carry = None;
            settling.clear();
            home.apart.clear();
        }
        if !home.editing {
            home.phases.clear();
            gliding = None;
            if swallow.is_some() || home.gone.is_some() {
                bin_now(&mut home, &mut s, &installed, visit, &mut swallow, &mut stage);
            }
        }
        if !home.editing && tremble_meter.0 > 0 {
            let (n, drew, first, last) = tremble_meter;
            println!("home: tremble {} frames, drawn avg {:.1} ms, a frame every {:.1} ms", n, drew.as_secs_f64() * 1000.0 / n as f64, last.duration_since(first).as_secs_f64() * 1000.0 / (n.max(2) - 1) as f64);
            tremble_meter = (0, Duration::ZERO, Instant::now(), Instant::now());
        }
        // (the frame clock wakes Home on the panel's grid: a frame is due when most of a period has
        // passed; a whole one, measured to the nanosecond, was missed by a hair every other frame)
        // Edit mode, every frame of the panel: the still picture turned tile by tile (or the tiles
        // gliding to new places), a tile carried over them, the key at the foot. A carried tile
        // is not a reason to draw Home whole: it was, on every move of the finger (53 to 85 ms).
        // (not under the power sheet: its frames are laid over Home as it stood)
        if home.editing && s.sheet.is_none() && tremble.elapsed() >= DISPLAY_PERIOD - Duration::from_millis(4) {
            let dt = tremble.elapsed().as_secs_f32().min(0.05);
            tremble=Instant::now();home.motion_ms=boot_at.elapsed().as_secs_f64()*1000.;
            let now = Instant::now();
            let tiles=Rect::new(0,violet::faceplate::px(bento::FIELD_Y),violet::W as i32,violet::H as i32);
            let mut shown = tiles;
            let deleting = home.deleting();
            home.foot.step(deleting, now);
            // a tile held at the top or the foot: Home scrolls under it, at a speed that comes
            // and goes on a spring, a little every frame (not twelve a move of the finger)
            if let (Some(cr), Some(d)) = (carry.as_mut().filter(|_| home.lifted.is_some()), drag.as_mut()) {
                let depth = if home.over_remove { 0.0 } else { carry::scroll_depth(d.at.1) };
                let by = cr.scroll_by(depth, dt, now);
                if by != 0.0 {
                    let was = home.scroll;
                    home.scroll = (home.scroll + by).clamp(0.0, home.max_scroll());
                    if home.scroll == was {
                        cr.stop_scrolling();
                    }
                    let shift = violet::faceplate::px(home.scroll) - violet::faceplate::px(was);
                    if shift != 0 {
                        grid.set(home.scroll);
                        if let Some(st) = flat.as_mut() {
                            shift_still(st, shift, &mut home, &s, &fonts, tiles);
                        }
                        if let Some(g) = gliding.as_mut() {
                            g.shift(-shift, &home, &s, &fonts, &mut stage, tiles, now);
                        }
                        // the rows above the tiles, under the status band, scroll too
                        let band = Rect::new(0, 0, violet::W as i32, tiles.y0);
                        home.still = true;
                        home.draw(&mut c, &fonts, &s, band);
                        home.still = false;
                        shown = shown.union(band);
                        let grab = cr.grab;
                        exchange(&mut home, &mut s, d, grab, &fonts, &mut stage, &mut gliding, &mut flat, &mut was_flat, Instant::now());
                    }
                }
            }
            // a tile let go into the bin: once the lid is shut the others close up, on the
            // curve of edit mode; `stays` after the drop the key says Done again
            if let Some(t) = home.foot.since_drop(now) {
                use violet::faceplate::interactions::edit_foot;
                // (os/shell.js: the gap closes 0.05 s after the lid has landed, 0.45 s after the drop)
                let close = edit_foot::SWALLOW + (edit_foot::bin::SHUT_AFTER + edit_foot::bin::LID_SHUTS + 0.05 - edit_foot::SWALLOW).max(0.0);
                // the lid lands (os/shell.js: at shutAfter + lidShuts × 0.55 after the drop)
                if !clacked && t >= edit_foot::bin::SHUT_AFTER + edit_foot::bin::LID_SHUTS * 0.55 {
                    clacked = true;
                    violet::haptic(edit_foot::bin::CLACK);
                }
                if let Some(sw) = swallow.as_mut().filter(|sw| !sw.closed && t >= close) {
                    sw.closed = true;
                    let from = gliding.as_ref().map_or_else(|| home.rects(&s.apps), |g| g.rects(&home, &s, now));
                    // (a finger already down on a tile keeps that tile, by name, as the indices shift)
                    let held = drag.as_ref().and_then(|d| d.tile).and_then(|i| s.apps.get(i)).map(|a| a.name.clone());
                    home.layout.take_off(&sw.id);
                    if let Err(err) = home.layout.save() { println!("home: layout save: {err}") }
                    s.apps = home.layout.visible(&installed, visit);
                    if let Some(d) = drag.as_mut() {
                        d.tile = held.and_then(|n| s.apps.iter().position(|a| a.name == n));
                    }
                    home.gone = None;
                    home.arrange(&s.apps);
                    let still = flat.take().or_else(|| was_flat.take());
                    gliding = Some(glide::Glide::start(&home, &s, &fonts, &mut stage, tiles, from, None, still, gliding.take(), Instant::now()));
                }
                if t >= edit_foot::bin::STAYS {
                    home.foot.rest(now);
                    if let Some(sw) = swallow.take() {
                        stage.keep(sw.sprite);
                    }
                }
            }
            // the tiles on their way down: once one is in its place it is part of the picture
            let cell_of = |home: &bento::Home, name: &str| s.apps.iter().position(|a| a.name == name).and_then(|i| home.tile_rect(i));
            let mut k = 0;
            while k < settling.len() {
                match cell_of(&home, &settling[k].name) {
                    Some(_) if settling[k].landing() && !settling[k].step(now) => k += 1,
                    Some(_) => {
                        let cr = settling.remove(k);
                        fold_carry(cr, &mut home, &s, &mut gliding, &mut flat, &mut stage, tiles);
                    }
                    None => {
                        let cr = settling.remove(k);
                        home.apart.retain(|n| *n != cr.name);
                        drop_still(&mut flat, &mut stage);
                    }
                }
            }
            let mut carried = None;
            if let Some(name) = carry.as_ref().map(|cr| cr.name.clone()) {
                match cell_of(&home, &name) {
                    Some(cell) => {
                        if carry.as_mut().is_some_and(|cr| cr.step(now)) {
                            if let Some(cr) = carry.take() {
                                fold_carry(cr, &mut home, &s, &mut gliding, &mut flat, &mut stage, tiles);
                            }
                        } else {
                            carried = Some(cell);
                        }
                    }
                    None => drop_carry(&mut carry, &mut home, &mut flat, &mut stage),
                }
            }
            let phases = home.phases_of(&s.apps);
            let drawing = Instant::now();
            if let Some(g) = gliding.as_mut() {
                if let Some(still) = g.frame(&mut c, &mut stage, &home, &s, tiles, &phases, home.motion_ms, now) {
                    println!("home: glide {} frames, drawn avg {:.1} ms, longest {:.1} ms", g.frames, g.drawing.as_secs_f64() * 1000.0 / g.frames.max(1) as f64, g.longest.as_secs_f64() * 1000.0);
                    flat = Some(still);
                    gliding = None;
                }
            } else {
                // the reference's tremble: Home drawn once still, every tile turned on its middle
                // each frame (tremble.rs)
                if flat.is_none() {
                    let mut still = was_flat.take().map(|f| f.canvas).filter(|c| c.w == violet::W && c.h == violet::H).unwrap_or_else(|| stage.screen());
                    home.still = true;
                    home.draw(&mut still,&fonts,&s,tiles);
                    home.still = false;
                    flat = Some(glide::Still { canvas: still, rects: home.rects(&s.apps) });
                }
                if let Some(still) = flat.as_ref() {
                    let mut rects = vec![Rect::new(0, 0, 0, 0); phases.iter().map(|p| p + 1).max().unwrap_or(0)];
                    for (i, app) in s.apps.iter().enumerate() {
                        if home.gone.as_deref() == Some(app.name.as_str()) || home.is_apart(&app.name) { continue; }
                        if let (Some(r), Some(&p)) = (home.tile_rect(i), phases.get(i)) { rects[p] = r; }
                    }
                    tremble::compose(&mut c, &still.canvas, &rects, tiles, home.motion_ms, violet::faceplate::g().chassis);
                }
            }
            if let (Some(sw), Some(t)) = (swallow.as_ref(), home.foot.since_drop(now)) {
                sw.draw(&mut c, t, tiles);
            }
            // the carried tile over the others (os.css: `.os-lift` z-index 3, the key 4)
            for cr in settling.iter_mut() {
                if let Some(cell) = cell_of(&home, &cr.name) {
                    cr.draw(&mut c, cell, tiles, violet::faceplate::g().chassis, now);
                }
            }
            if let (Some(cr), Some(cell)) = (carry.as_mut(), carried) {
                cr.draw(&mut c, cell, tiles, violet::faceplate::g().chassis, now);
            }
            home.draw_done(&mut c);
            show(&mut c, &mut screen, shown, &home, &s);
            if tremble_meter.0 == 0 {
                tremble_meter.2 = drawing;
            }
            tremble_meter = (tremble_meter.0 + 1, tremble_meter.1 + drawing.elapsed(), tremble_meter.2, Instant::now());
        }
        // edit mode has ended: the key at the foot goes down over Home, the strip it passes
        // through drawn anew each frame (os.css `.os-done` on the snap spring)
        if !home.editing && s.sheet.is_none() && home.foot.key_moving() && tremble.elapsed() >= DISPLAY_PERIOD - Duration::from_millis(4) {
            tremble = Instant::now();
            home.foot.step(false, Instant::now());
            let r = bento::Home::foot_sweep();
            // (Home under the key is drawn once, without it — `still` leaves it out —, and the
            // key laid over a copy of that each frame: the tiles there were drawn anew every
            // frame)
            let under = foot_under.get_or_insert_with(|| {
                let mut u = was_flat.take().map(|f| f.canvas).filter(|u| u.w == c.w && u.h == c.h).unwrap_or_else(|| stage.screen());
                u.set_clip(r);
                home.still = true;
                home.draw(&mut u, &fonts, &s, r);
                home.still = false;
                u.reset_clip();
                u
            });
            c.copy_rows(under, r.y0, r.y1);
            home.draw_done(&mut c);
            show(&mut c, &mut screen, r, &home, &s);
        }
        // (kept while the key is on the glass: at Done it is still up and not yet moving, its
        // spring set off at the top of the next pass, and Home under it was copied there)
        if home.editing || !home.foot.shown() {
            if let Some(u) = foot_under.take() {
                stage.keep_screen(u);
            }
        }
        // the power sheet coming up or going down, over Home as it stood
        if s.sheet.as_ref().is_some_and(|sh| sh.moving()) && sheet_drawn.elapsed() >= DISPLAY_PERIOD - Duration::from_millis(4) {
            sheet_drawn = Instant::now();
            let all = c.bounds();
            let gone = match s.sheet.as_mut() {
                Some(sh) => {
                    sh.y.advance(sheet_drawn);
                    sh.closing && !sh.moving()
                }
                None => false,
            };
            if gone {
                // down: Home as it was under it (with its glass again), or drawn whole if it
                // was not kept
                s.sheet = None;
                match sheet_under.take() {
                    Some(under) => {
                        c.copy_rows(&under, 0, c.h as i32);
                        show(&mut c, &mut screen, all, &home, &s);
                    }
                    None => draw(&mut c, &mut s, &home, &glance, &mut screen),
                }
            } else if let (Some(sh), Some(under)) = (s.sheet.as_ref(), sheet_under.as_ref()) {
                sheet::frame(&mut c, under, &fonts, sh, all);
                show(&mut c, &mut screen, all, &home, &s);
            } else {
                draw(&mut c, &mut s, &home, &glance, &mut screen);
            }
        }
        // a tile pressed, going down or coming back up on the press spring
        if let Some(p) = press.as_mut() {
            let now = Instant::now();
            // (the tiles moved under it, a scroll begun after the finger slid off sideways: they
            // are drawn where they now stand, and the press is over)
            let moved = s.apps.iter().position(|a| a.name == p.name).and_then(|i| home.tile_rect(i)) != Some(p.rect);
            if home.editing || home.searching || pull.is_some() || grid.moving() || moved {
                press = None;
            } else if p.moving() && now.saturating_duration_since(p.drawn) >= DISPLAY_PERIOD - Duration::from_millis(4) {
                let r = p.rect;
                p.frame(&mut c, now);
                show(&mut c, &mut screen, r, &home, &s);
                if p.over() {
                    // back at its size: the tile as Home draws it
                    press = None;
                    home.draw(&mut c, &fonts, &s, r);
                    show(&mut c, &mut screen, r, &home, &s);
                }
            } else if p.over() {
                press = None;
            }
        }
        if home.searching && pull.is_none() {
            // the keyboard's own time: delete repeats while held, the letter above the finger goes
            let (keys, redraw) = home.keyboard.tick();
            if redraw || !keys.is_empty() {
                typed(&mut home, &s, keys, &mut c, &fonts, &mut screen, None);
            }
        }
        // the tile an application landed in, a frame each frame of the panel; whole again at the end
        if let Some(l) = landing.as_mut() {
            let now = Instant::now();
            if home.editing || home.searching || pull.is_some() || grid.moving() || l.over(now) {
                let r = l.rect;
                println!("{}", l.report());
                landing = None;
                home.draw(&mut c, &fonts, &s, r);
                show(&mut c, &mut screen, r, &home, &s);
            } else if now.saturating_duration_since(l.drawn) >= DISPLAY_PERIOD - Duration::from_millis(4) {
                let r = l.rect;
                l.frame(&mut c, now);
                show(&mut c, &mut screen, r, &home, &s);
            }
        }
        // while a finger or a throw moves the tiles, nothing else is drawn or asked for
        if drag.is_some() || on_keys || grid.moving() { continue; }
        if !polling {
            let full = last_status.elapsed() >= Duration::from_secs(2);
            if full || last_agent.elapsed() >= Duration::from_millis(if s.agent.active() { 120 } else { 500 }) {
                if full { last_status = Instant::now(); }
                last_agent = Instant::now();
                polling = requests.send((full, s.clone())).is_ok();
            }
        }
        // Home whole again a moment after a pull (see above), when nothing moves
        if redraw_after.is_some_and(|at| Instant::now() >= at) && pull.is_none() && landing.is_none() {
            redraw_after = None;
            draw(&mut c, &mut s, &home, &glance, &mut screen);
        }
        // search's picture, drawn ahead a strip a frame while nothing else moves, so the first
        // frame of a pull has it at hand (drawn there it held the finger 70 to 85 ms on the phone)
        if focused && pull.is_none() && landing.is_none() && !home.searching && !home.editing && s.sheet.is_none() {
            // and once it is there, every canvas edit mode will want, one a frame (glide.rs
            // `Stage::prepare`): the first long press and the first carry find them made
            // (not while the tiles coast or a finger is down: a canvas of the screen's size made
            // is a few ms on the phone, kept out of the frames of a movement; nor after memory
            // ran low, until Home is shown anew)
            if pull::prepare(&mut home, &s, &fonts) && ahead && press.is_none() && drag.is_none() && !grid.moving() && !home.foot.key_moving() {
                stage.prepare(&tile_sizes(&home, &s));
            }
        }
        if !home.searching && !home.editing && s.sheet.is_none() {
            let pictures_began = Instant::now();
            let before = home.motion_ms;
            home.motion_ms = boot_at.elapsed().as_secs_f64() * 1000.0;
            let mut dirty = Rect::new(0, 0, 0, 0);
            // a tile whose application makes or hears sound moves with it: thirty times a
            // second its level is read and handed to the picture
            let listen = last_sound.elapsed() >= Duration::from_millis(33);
            let dt = last_sound.elapsed().as_secs_f32();
            if listen {
                last_sound = Instant::now();
            }
            for i in 0..s.apps.len() {
                let name = s.apps[i].name.clone();
                // (the tile an application is landing in is drawn by its landing; one going down
                // or up under a finger by its press)
                if landing.as_ref().is_some_and(|l| l.name == name) || press.as_ref().is_some_and(|p| p.moving() && p.name == name) {
                    continue;
                }
                // (only the applications whose picture moves with a sound tell one: Music and
                // Recorder; asking every running application thirty times a second cost Home
                // its frames after an app closed)
                let tells = matches!(name.to_lowercase().as_str(), "music" | "recorder" | "locomo");
                let sounding = listen && tells && s.running.contains(&s.apps[i].path());
                let level = if sounding { violet::faceplate::sound_of(&name) } else { None };
                let moved = match level {
                    Some(level) => {
                        home.live.entry(name).or_default().push(level, dt);
                        true
                    }
                    None if listen => home.live.remove(&name).is_some(),
                    None => false,
                };
                let area = if moved { home.picture_rect(i) } else { home.changed_picture(&s, i, before) };
                if let Some(r) = area {
                    home.draw(&mut c, &fonts, &s, r);
                    dirty = dirty.union(r);
                }
            }
            // the pictures' films go at their own pace (12 to 20 a second): not a movement for
            // the meter, whose "home: movement" lines are for the tiles under a finger
            if !dirty.is_empty() && !grid.moving() && drag.as_ref().is_none_or(|d| !d.moved) {
                violet::frame::paced();
            }
            show(&mut c, &mut screen, dirty, &home, &s);
            let took = pictures_began.elapsed();
            if took > Duration::from_millis(12) {
                println!("home: pictures took {} ms ({} running, area {}x{})", took.as_millis(), s.running.len(), dirty.width(), dirty.height());
            }
        }
        if last_fetch.elapsed() > Duration::from_secs(if online { 3600 } else { 60 }) {
            last_fetch = Instant::now();
            refresh();
        }
        if let Ok((full, update)) = snapshots.try_recv() {
            polling = false;
            let (apps, running, shield, wifi, battery, charging, listening, notice, can_lock, agent) = (
                s.apps.clone(),
                s.running.clone(),
                s.shield.clone(),
                s.wifi,
                s.battery,
                s.charging,
                s.listening,
                s.notice.clone(),
                s.can_lock,
                s.agent.clone(),
            );
            s.agent = update.agent;
            if full {
                installed=update.apps;
                s.apps=home.layout.visible(&installed,visit);
                s.running = update.running;
                s.shield = update.shield;
                s.wifi = update.wifi;
                s.battery = update.battery;
                s.charging = update.charging;
                s.listening = update.listening;
                s.notice = update.notice;
                s.can_lock = update.can_lock;
                if apps != s.apps { art.prepare(&fonts, &s.apps); }
            }
            if apps != s.apps {
                home.arrange(&s.apps);
                // the tiles moved: a landing's box is not its tile's any more, and while
                // something else is in front the runtime is told where they stand now (land.rs)
                landing = None;
                if !focused { land::publish(&home, &s); }
            }
            if wifi != ui::WifiStatus::Connected && s.wifi == ui::WifiStatus::Connected && glance.is_none() {
                last_fetch = Instant::now();
                refresh();
            }
            let tick = glance.as_ref().and_then(|g| g.now()).map(|t| (t.day, t.hour, t.minute));
            if tick != shown_tick
                || apps != s.apps
                || running != s.running
                || shield != s.shield
                || wifi != s.wifi
                || battery != s.battery
                || charging != s.charging
                || listening != s.listening
                || notice != s.notice
                || can_lock != s.can_lock
                || agent != s.agent
            {
                shown_tick = tick;
                if home.editing && s.sheet.is_none() {
                    // edit mode's frames draw the tiles: Home's rows above them are drawn here,
                    // and its still picture anew only if the tiles show something else now (Home
                    // drawn whole, every minute as the clock turned, was 50 ms on the phone)
                    s.now = glance.as_ref().and_then(|g| g.now());
                    if apps != s.apps || running != s.running {
                        drop_still(&mut flat, &mut stage);
                    }
                    let band = Rect::new(0, 0, violet::W as i32, violet::faceplate::px(bento::FIELD_Y));
                    home.still = true;
                    home.draw(&mut c, &fonts, &s, band);
                    home.still = false;
                    show(&mut c, &mut screen, band, &home, &s);
                } else {
                    draw(&mut c, &mut s, &home, &glance, &mut screen);
                }
                // (a tile still taking its landing is drawn at its size of the moment again)
                if let Some(l) = landing.as_mut() {
                    let r = l.rect;
                    l.frame(&mut c, Instant::now());
                    show(&mut c, &mut screen, r, &home, &s);
                }
            }
        }
    }
}

#[cfg(test)]
mod preview {
    use super::ui;

    #[test]
    fn the_glass_is_on_home_once_scrolled_and_frost_alone_lays_the_tone() {
        let _look = violet::faceplate::look::hold_worn();
        // round 27: always there on Home (edit mode too) once it has scrolled; not under search
        // or the power sheet; at 0 only the ground lies under the status bar
        let mut s = state(0);
        let mut home = super::bento::Home::new();
        assert_eq!(super::edge_scroll(&home, &s), None);
        home.scroll = 14.0;
        assert_eq!(super::edge_scroll(&home, &s), Some(14.0));
        home.editing = true;
        assert_eq!(super::edge_scroll(&home, &s), Some(14.0));
        home.searching = true;
        assert_eq!(super::edge_scroll(&home, &s), None);
        home.searching = false;
        s.sheet = Some(Default::default());
        assert_eq!(super::edge_scroll(&home, &s), None);
        // topEdge by name: frost the tone, glass (and round 24's blur, read as glass) none
        use violet::faceplate::look::settings_from;
        assert_eq!(super::tint_of(&settings_from(&[("topEdge", "frost")]), 0xff12_3456), Some(0xff12_3456));
        assert_eq!(super::tint_of(&settings_from(&[("topEdge", "glass")]), 0xff12_3456), None);
        assert_eq!(super::tint_of(&settings_from(&[("topEdge", "blur")]), 0xff12_3456), None);
        assert_eq!(super::tint_of(&settings_from(&[]), 0xff12_3456), None);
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
            pull.release(speed);
            let opened = pull.target == Some(1.0);
            let t0 = Instant::now();
            for f in 1..200 {
                let done = pull.step_at(t0 + Duration::from_micros(16_667 * f));
                if done {
                    break;
                }
                pull.draw(&mut cv, &mut home, &s, &fonts);
                frames.push(cv.px.to_vec());
            }
            // what Home draws once the pull is over
            home.searching = opened;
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
        for (name, last) in report {
            assert!(last < 0.002, "{name}: the frame after the pull differs from its last frame by {last}");
        }
    }

    /// What a frame of edit mode costs while tiles glide to new places and sizes (Round 24):
    /// `cargo test -p home --release -- --ignored --nocapture glide_frame_time`. Compass is
    /// stepped through its three sizes; each glide is drawn frame by frame at 60 a second.
    #[test]
    #[ignore]
    fn glide_frame_time() {
        use std::time::{Duration, Instant};
        use violet::{Canvas, Fonts, Rect, H, W};
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
        let fonts = Fonts::faceplate();
        let mut s = state(0);
        s.apps = "music recorder calculator compass notes maps chess health pixels store settings"
            .split(' ')
            .map(|n| ui::App { name: n.into(), title: n.into() })
            .collect();
        let mut home = super::bento::Home::new();
        home.layout = Default::default();
        home.editing = true;
        home.arrange(&s.apps);
        let tiles = Rect::new(0, violet::faceplate::px(super::bento::FIELD_Y), W as i32, H as i32);
        let mut cv = Canvas::new(W, H);
        let mut stage = super::glide::Stage::default();
        let still_of = |home: &mut super::bento::Home, s: &ui::State| {
            let mut still = Canvas::new(W, H);
            home.still = true;
            home.draw(&mut still, &fonts, s, tiles);
            home.still = false;
            super::glide::Still { canvas: still, rects: home.rects(&s.apps) }
        };
        let began = Instant::now();
        let full = still_of(&mut home, &s);
        println!("edit mode's still picture drawn anew: {:.2} ms", began.elapsed().as_secs_f64() * 1000.0);
        let mut still = Some(full);
        for step in 0..3 {
            let i = s.apps.iter().position(|a| a.name == "compass").unwrap();
            let from = home.rects(&s.apps);
            let next = home.next_size(i);
            home.resize_in_place(&s.apps.clone(), "compass", next);
            let order = home.layout.order.clone();
            s.apps.sort_by_key(|a| order.iter().position(|n| *n == a.name).unwrap_or(usize::MAX));
            home.arrange(&s.apps);
            let began = Instant::now();
            let mut g = super::glide::Glide::start(&home, &s, &fonts, &mut stage, tiles, from, Some("compass".into()), still.take(), None, Instant::now());
            let start = began.elapsed();
            let phases = home.phases_of(&s.apps);
            let t0 = Instant::now();
            let mut times = Vec::new();
            for f in 0..40 {
                let now = t0 + Duration::from_micros(16_667 * f);
                let drawing = Instant::now();
                let done = g.frame(&mut cv, &mut stage, &home, &s, tiles, &phases, f as f64 * 16.7, now);
                times.push(drawing.elapsed().as_secs_f64() * 1000.0);
                if let Some(st) = done {
                    still = Some(st);
                    break;
                }
            }
            let mean = times.iter().sum::<f64>() / times.len() as f64;
            let most = times.iter().cloned().fold(0.0, f64::max);
            println!("compass to {next:?}: the glide's start {:.2} ms; {} frames, a frame {mean:.2} ms on average, {most:.2} ms at most", start.as_secs_f64() * 1000.0, times.len());
        }
        // the trembling alone, for comparison (tremble.rs, the same picture)
        let st = still.unwrap();
        let phases = home.phases_of(&s.apps);
        let mut rects = vec![Rect::new(0, 0, 0, 0); phases.len()];
        for (i, p) in phases.iter().enumerate() {
            rects[*p] = home.tile_rect(i).unwrap();
        }
        let began = Instant::now();
        for f in 0..60 {
            super::tremble::compose(&mut cv, &st.canvas, &rects, tiles, f as f64 * 16.7, violet::faceplate::g().chassis);
        }
        println!("a frame of trembling alone: {:.2} ms", began.elapsed().as_secs_f64() * 1000.0 / 60.0);
        let began = Instant::now();
        for _ in 0..60 {
            home.draw_done(&mut cv);
        }
        println!("the key at the foot: {:.3} ms", began.elapsed().as_secs_f64() * 1000.0 / 60.0);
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
            launch_error: None,
            notice: None,
            can_lock: true,
            shield: ui::Shield { known: true, on: true, linked: true, warnings: 0 },
            wifi: ui::WifiStatus::Connected,
            battery: 84,
            charging: true,
            listening: true,
            agent: Default::default(),
            anim_tick: 0,
            row_scroll: [0; ui::CATEGORY_COUNT],
            sheet: None,
        }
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

    #[test]
    fn grid_order() {
        let _look = violet::faceplate::look::hold_worn();
        let apps = ui::apps("scorekeeper\tScorekeeper\nsettings\tSettings\nhome\tHome\nmusic\tMusic\nladybird\tLadybird\n");
        let names: Vec<&str> = apps.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["music", "settings", "ladybird", "scorekeeper"]);
        assert_eq!(apps[1].title, "Settings");
    }
}
