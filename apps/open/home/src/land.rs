//! What Home and the runtime do together as an application opens over Home and goes home again.
//! (The window's movement is the runtime's alone, runtime/open/moving.rs: it comes out of the tile
//! and lands in it, and nothing of Home moves for that.)
//!
//! - The runtime knows where the tile is from Home's own list (`publish`): every tile and where it
//!   stands, written whenever something comes in front of Home, so the app goes back to the tile as
//!   Home shows it now (scrolled, resized in edit mode, a row or a tile), whichever way the app was
//!   opened.
//! - Home in front again takes touches first and catches up with what changed later (since.rs).
//! - Home's surface is read by the runtime at any moment, so nothing half drawn may stand in it
//!   (`draw_apart`).
//!
//! And a tile that is new on Home arrives (`Landing`): drawn once on its own (glide.rs
//! `draw_alone_in`), each frame its pixels are set at its size about its middle within its own box.
use std::time::Instant;

use crate::bento::Home;
use crate::ui::State;
use violet::{Canvas, Rect};

/// Where the runtime reads Home's tiles (runtime/open/device.rs `HOME_TILES`; Home's manifest
/// lets it write there).
pub const TILES: &str = "/tmp/.home-tiles";
/// How long a new tile takes to arrive (s).
const INSTALL_ARRIVAL: f32 = 0.20;
/// One frame of the panel (s): a frame drawn now is on the glass this much later, so it is
/// drawn for then.
const LEAD: f32 = 1.0 / 60.0;

/// Home's tiles as the runtime reads them: "/apps/NAME x y w h" a line, device pixels, under a
/// first line "ground 0xAARRGGBB", the tone of Home's ground (the look's `chassis`): the runtime
/// fills the hole the closing application's tile leaves with it (round 4). The runtime finds an
/// application's line by its first word, so the line is passed over by a reader that does not
/// know it.
pub fn list(home: &Home, s: &State) -> String {
    let mut out = format!("ground 0x{:08X}\n", violet::faceplate::look().ground.chassis | 0xff00_0000);
    // (9 Dec) the tiles' corner as Home draws them (fp::tile: the look's `corner.tile`, 20 in
    // Studio), device px: a window has it while it is its tile (app_motion.rs `corner_of`, `look`)
    out.push_str(&format!("corner {}\n", corner()));
    for (i, app) in s.apps.iter().enumerate() {
        if app.name.starts_with(crate::edit::SUGGEST) {
            continue;
        }
        if let Some(r) = home.tile_rect(i) {
            out.push_str(&format!("{} {} {} {} {}\n", app.path(), r.x0, r.y0, r.width(), r.height()));
        }
    }
    out
}

/// The corner of Home's tiles, device px.
pub fn corner() -> i32 {
    (violet::faceplate::look().corner.tile * violet::faceplate::SCALE).round() as i32
}

/// Tell the runtime where every tile stands now (both `/tmp/.home-tiles` for app-motion
/// landing and `/tmp/.ui-tree-home.json` for semantic UI tree inspection).
pub fn publish(home: &Home, s: &State) {
    #[cfg(test)]
    crate::phone::tiles_are(&list(home, s));
    // (on the Mac too: the host's scenes of the landing read it, tools/faceplate_scenes_home30.py)
    if let Err(err) = std::fs::write(TILES, list(home, s)) {
        println!("home: tiles not told: {err}");
    }
    let _ = violet::faceplate::semantics::publish(&ui_tree(home, s));
}

/// Build the `violet.ui_tree.v1` semantic snapshot of Home's current laid-out tiles & controls.
pub fn ui_tree(home: &Home, s: &State) -> violet::faceplate::semantics::UiTreeSnapshot {
    use violet::faceplate::semantics::{UiElement, UiTreeSnapshot};
    let mut elements = Vec::with_capacity(s.apps.len() + 3);
    for (i, app) in s.apps.iter().enumerate() {
        if app.name.starts_with(crate::edit::SUGGEST) {
            continue;
        }
        if let Some(r) = home.tile_rect(i) {
            let label = home.layout.names.get(&app.name).cloned().unwrap_or_else(|| app.title.clone());
            let mut el = UiElement::from_rect(format!("tile.{}", app.name), "app_tile", label, r);
            el.package = Some(app.name.clone());
            el.running = s.running.contains(&app.path());
            el.lead = i == 0;
            elements.push(el);
        }
    }
    if let Some(k) = home.key_layout(s) {
        let r = violet::faceplate::bounds(k.key.0, k.key.1, k.key.2, k.key.3);
        elements.push(UiElement::from_rect("home.agent_key", "button", "Ask Violet", r));
    }
    if let Some(r) = home.update_rect() {
        elements.push(UiElement::from_rect("home.update_card", "card", "Update", r));
    }
    if let Some(r) = home.mac_offer_rect() {
        let label = s.mac_offer.as_ref().map_or_else(|| "From your Mac".to_string(), |o| o.title.clone());
        elements.push(UiElement::from_rect("home.mac_offer_card", "card", label, r));
        if s.mac_offer.as_ref().is_none_or(|o| o.dismissible()) {
            elements.push(UiElement::from_rect("home.mac_offer_dismiss", "button", "Dismiss", crate::mac_offer::dismiss_rect(r)));
        }
    }
    if let Some(r) = home.build_rect() {
        elements.push(UiElement::from_rect("home.build_card", "card", "Build", r));
    }
    UiTreeSnapshot {
        app: String::from("home"),
        scroll_y: violet::faceplate::px(home.scroll),
        editing: home.editing,
        searching: home.searching,
        elements,
    }
}

/// A tile that is new on Home, as it arrives.
pub struct Landing {
    pub name: String,
    pub rect: Rect,
    sprite: Canvas,
    began: Instant,
    /// the last frame drawn
    pub drawn: Instant,
    /// frames, the time drawing them and the longest, for the log ("home: arrival")
    frames: u32,
    drawing: std::time::Duration,
    longest: std::time::Duration,
}

impl Landing {
    /// Give the newly installed top tile a brief entrance, on a canvas of `stage`.
    pub fn install_arrival_in(home: &Home, s: &State, stage: &mut crate::stage::Stage) -> Option<Self> {
        // (one that was made here stands there already: build.rs)
        let app = s.apps.first().filter(|app| home.layout.new_apps.contains(&app.name) && !crate::build::lands(&app.title))?;
        let rect = home.tile_rect(0)?;
        let canvas = stage.canvas(rect.width().max(1) as usize, rect.height().max(1) as usize);
        let sprite = crate::stage::draw_alone_in(home, s, 0, canvas)?;
        let now = Instant::now();
        Some(Landing { name: app.name.clone(), rect, sprite, began: now, drawn: now, frames: 0, drawing: Default::default(), longest: Default::default() })
    }

    /// Return the pooled tile canvas when it is there.
    pub fn into_canvas(self) -> Canvas {
        self.sprite
    }

    /// Seconds into it for a frame drawn at `now`: the time it will be on the glass.
    fn t(&self, now: Instant) -> f32 {
        now.saturating_duration_since(self.began).as_secs_f32() + LEAD
    }

    pub fn over(&self, now: Instant) -> bool {
        self.t(now) >= INSTALL_ARRIVAL
    }

    /// Its size at `now`, a part of its own.
    pub fn scale(&self, now: Instant) -> f32 {
        1.0 - 0.06 * (1.0 - (self.t(now) / INSTALL_ARRIVAL).clamp(0.0, 1.0)).powi(3)
    }

    /// How fast its size changes at `now` (a part of its own a second).
    pub fn rate(&self, now: Instant) -> f32 {
        let h = 0.001;
        (self.scale(now + std::time::Duration::from_secs_f32(h)) - self.scale(now)) / h
    }

    /// One frame into `out`: the ground of its box, and the tile in it at its size of the moment.
    pub fn frame(&mut self, out: &mut Canvas, now: Instant) {
        self.drawn = now;
        let began = Instant::now();
        scaled(out, &self.sprite, self.rect, self.scale(now), violet::faceplate::g().chassis);
        let took = began.elapsed();
        self.frames += 1;
        self.drawing += took;
        self.longest = self.longest.max(took);
    }

    /// For the log, when it is over.
    pub fn report(&self) -> String {
        format!(
            "home: arrival of {} {}x{}, {} frames, drawn avg {:.1} ms, longest {:.1} ms",
            self.name,
            self.rect.width(),
            self.rect.height(),
            self.frames,
            self.drawing.as_secs_f64() * 1000.0 / self.frames.max(1) as f64,
            self.longest.as_secs_f64() * 1000.0
        )
    }
}

/// Home's surface is read by the runtime at any moment: round an application opening or closing
/// over Home, and for the sign it goes into (runtime/open/stage.rs).
/// Home drawn whole straight into it (the ground over everything first, then tile by tile: 50 to
/// 85 ms on the phone) was seen half drawn there, its tiles missing or half there round the window
/// and in its face (the owner, 9 December). So Home is drawn whole apart, into `apart` (a canvas
/// of the screen's size, `stage::Stage::screen`), and only then put into the surface `c`, row by
/// row and only where it changed: every row the runtime reads is Home as it was or as it is.
/// `draw` draws what is within the rectangle it is given. The rows that changed.
pub fn draw_apart(c: &mut Canvas, apart: &mut Canvas, r: Rect, draw: impl FnOnce(&mut Canvas, Rect)) -> u32 {
    let r = r.intersect(c.bounds());
    if r.is_empty() {
        return 0;
    }
    if (apart.w, apart.h) != (c.w, c.h) {
        // (no canvas apart: drawn in place, as it was)
        draw(c, r);
        return r.height() as u32;
    }
    apart.reset_clip();
    draw(apart, r);
    settle(c, apart, r)
}

/// The rows of `r` where `from` differs from `c`, put into `c`. How many.
pub fn settle(c: &mut Canvas, from: &Canvas, r: Rect) -> u32 {
    let r = r.intersect(c.bounds()).intersect(from.bounds());
    let mut changed = 0;
    for y in r.y0..r.y1 {
        let at = y as usize * c.w;
        let (a, b) = (at + r.x0 as usize, at + r.x1 as usize);
        if c.px[a..b] != from.px[a..b] {
            c.px[a..b].copy_from_slice(&from.px[a..b]);
            changed += 1;
        }
    }
    changed
}

/// `sprite` (the size of `rect`) into `out` at `rect`, `k` times its size about its middle,
/// sampled between pixels; the rest of the box is `ground`.
pub fn scaled(out: &mut Canvas, sprite: &Canvas, rect: Rect, k: f32, ground: u32) {
    scaled_in(out, sprite, rect, k, ground, Rect::new(0, 0, out.w as i32, out.h as i32));
}

/// `scaled`, only within `clip`.
pub fn scaled_in(out: &mut Canvas, sprite: &Canvas, rect: Rect, k: f32, ground: u32, clip: Rect) {
    let area = rect.intersect(Rect::new(0, 0, out.w as i32, out.h as i32)).intersect(clip);
    if area.is_empty() || sprite.w == 0 || sprite.h == 0 {
        return;
    }
    let (w, h) = (sprite.w as i32, sprite.h as i32);
    let k = k.clamp(0.5, 1.0);
    // where a pixel's middle falls in the sprite, in 1/256 of a pixel, per column and row
    let at = |d: i32, size: i32| -> i32 {
        let c = size as f32 / 2.0;
        (((d as f32 + 0.5 - c) / k + c - 0.5) * 256.0).round() as i32
    };
    thread_local! {
        static COLS: std::cell::RefCell<Vec<i32>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    COLS.with(|buf| {
        let mut cols = buf.borrow_mut();
        cols.clear();
        cols.extend((area.x0..area.x1).map(|x| at(x - rect.x0, w)));
        let len = cols.len();
        let sw = sprite.w;
        // a sample outside the sprite is the ground (its edge is then softened into it)
        let px = |sx: i32, sy: i32| -> u32 {
            if sx < 0 || sy < 0 || sx >= w || sy >= h { ground } else { sprite.px[(sy * w + sx) as usize] }
        };
        let ground_opaque = 0xff00_0000 | ground;
        let row_of = |sy: i32| (sy >= 0 && sy < h).then(|| &sprite.px[sy as usize * sw..(sy as usize + 1) * sw]);
        for y in area.y0..area.y1 {
            let fy = at(y - rect.y0, h);
            let (sy, wy) = (fy >> 8, (fy & 255) as u32);
            let row = y as usize * out.w + area.x0 as usize;
            if sy < -1 || sy >= h {
                out.px[row..row + len].fill(ground_opaque);
                continue;
            }
            let rows = row_of(sy).zip(row_of(sy + 1));
            let mut n = 0;
            while n < len {
                let fx = cols[n];
                let (sx, wx) = (fx >> 8, (fx & 255) as u32);
                if let Some((top, bottom)) = rows.filter(|_| sx >= 0 && sx + 1 < w) {
                    let (sxu, c) = (sx as usize, top[sx as usize]);
                    if top[sxu + 1] == c && bottom[sxu] == c && bottom[sxu + 1] == c {
                        let last = sxu + 1 + same_run(&top[sxu + 2..], &bottom[sxu + 2..], c);
                        let mut m = n + 1;
                        while m < len && (cols[m] >> 8) as usize + 1 <= last {
                            m += 1;
                        }
                        out.px[row + n..row + m].fill(0xff00_0000 | c);
                        n = m;
                        continue;
                    }
                } else if sx < -1 || sx >= w {
                    let mut m = n + 1;
                    while m < len {
                        let msx = cols[m] >> 8;
                        if msx >= -1 && msx < w {
                            break;
                        }
                        m += 1;
                    }
                    out.px[row + n..row + m].fill(ground_opaque);
                    n = m;
                    continue;
                }
                let top = violet::canvas::mix_w(px(sx, sy), px(sx + 1, sy), wx);
                let bottom = violet::canvas::mix_w(px(sx, sy + 1), px(sx + 1, sy + 1), wx);
                out.px[row + n] = violet::canvas::mix_w(top, bottom, wy);
                n += 1;
            }
        }
    });
}

/// How many pixels from the start of `top` and `bottom` (as long as each other) are both `c`.
#[inline(always)]
fn same_run(top: &[u32], bottom: &[u32], c: u32) -> usize {
    let n = top.len().min(bottom.len());
    let mut i = 0;
    while i + 8 <= n {
        let mut all = true;
        for j in 0..8 {
            all &= (top[i + j] == c) & (bottom[i + j] == c);
        }
        if !all {
            break;
        }
        i += 8;
    }
    while i < n && top[i] == c && bottom[i] == c {
        i += 1;
    }
    i
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tile_at_its_own_size_is_its_own_pixels_and_smaller_has_ground_round_it() {
        let ground = 0xff10_1010;
        let mut sprite = Canvas::new(40, 20);
        for (n, p) in sprite.px.iter_mut().enumerate() {
            *p = 0xff00_0000 | (n as u32 * 997) & 0xffffff;
        }
        let rect = Rect::new(10, 30, 50, 50);
        let mut out = Canvas::new(80, 80);
        scaled(&mut out, &sprite, rect, 1.0, ground);
        for y in 0..20 {
            for x in 0..40 {
                assert_eq!(out.px[(30 + y) * 80 + 10 + x], sprite.px[y * 40 + x]);
            }
        }
        let mut solid = Canvas::new(40, 20);
        solid.px.iter_mut().for_each(|p| *p = 0xffff_ffff);
        scaled(&mut out, &solid, rect, 0.9, ground);
        // its corners are the ground now, its middle the tile, nothing outside its box touched
        assert_eq!(out.px[30 * 80 + 10], ground);
        assert_eq!(out.px[40 * 80 + 30], 0xffff_ffff);
        assert_eq!(out.px[29 * 80 + 10], 0xff00_0000);
    }

    /// Home drawn whole while a window closes over it: what the runtime may read from its surface
    /// at any moment is never a half-drawn Home (the ground laid over everything first, the tiles
    /// coming one by one), only Home as it was or as it is; unchanged, nothing is written.
    #[test]
    fn home_drawn_whole_under_a_window_is_never_seen_half_drawn() {
        let _look = violet::faceplate::look::hold_worn();
        let fonts = violet::Fonts::load();
        let mut home = Home::new();
        let listing: String = crate::ui::BUILT_IN.iter().map(|(n, t)| format!("{n}\t{t}\n")).collect();
        let mut s = state(crate::ui::apps(&listing));
        home.arrange(&s.apps);
        let (w, h) = (violet::W, violet::H);
        let all = Rect::new(0, 0, w as i32, h as i32);
        // Home at rest, as its surface holds it while the app is in front
        let mut surface = Canvas::new(w, h);
        home.draw(&mut surface, &fonts, &s, all);
        let rest = surface.px.to_vec();
        // drawn whole again (the hand-over at the release): never into the surface itself, and
        // with nothing changed, not one row of it is written
        let mut apart = Canvas::new(w, h);
        let at = surface.px.as_ptr() as usize;
        let changed = draw_apart(&mut surface, &mut apart, all, |cv, r| {
            assert_ne!(cv.px.as_ptr() as usize, at, "drawn apart, not in the surface the runtime reads");
            home.draw(cv, &fonts, &s, r);
        });
        assert_eq!(changed, 0, "nothing changed: nothing written");
        assert!(surface.px[..] == rest[..]);
        // something changed (an app opened: its tile's lamp): only those rows, each whole
        s.running.insert(s.apps[2].path());
        let mut fresh = Canvas::new(w, h);
        home.draw(&mut fresh, &fonts, &s, all);
        let changed = draw_apart(&mut surface, &mut apart, all, |cv, r| home.draw(cv, &fonts, &s, r));
        assert!(surface.px[..] == fresh.px[..], "Home as it is now");
        let differ = (0..h).filter(|&y| rest[y * w..(y + 1) * w] != fresh.px[y * w..(y + 1) * w]).count() as u32;
        assert_eq!(changed, differ, "only the rows that changed");
        // one tile's rectangle alone (a landing cut short): nothing outside it touched
        let r = home.tile_rect(1).unwrap();
        let before = surface.px.to_vec();
        s.running.clear();
        draw_apart(&mut surface, &mut apart, r, |cv, r| home.draw(cv, &fonts, &s, r));
        for y in 0..h {
            for x in 0..w {
                if !r.contains(x as i32, y as i32) {
                    assert_eq!(surface.px[y * w + x], before[y * w + x]);
                }
            }
        }
    }

    fn state(apps: Vec<crate::ui::App>) -> crate::ui::State {
        crate::ui::State {
            now: None,
            apps,
            running: Default::default(),
            pressed: None,
            notice: None,
            can_lock: false,
            shield: Default::default(),
            wifi: crate::ui::WifiStatus::Off,
            wifi_name: String::new(),
            wifi_joining: false,
            battery: -1,
            charging: false,
            listening: false,
            agent: Default::default(),
            setup: crate::ui::Setup::Ready,
            anim_tick: 0,
            row_scroll: [0; crate::ui::CATEGORY_COUNT],
            build: None,
            built: None,
            update: None,
            mac_offer: None,
            offer_sheet: None,
            changed: None,
        }
    }

    /// Home as the runtime finds it when an application opens over it, for the films of opening
    /// and closing (tests/integration/scenarios/closing.rs): with HOME_OUT set to a folder its
    /// frame, light and dark, as raw 720 x 1600 0xAARRGGBB, and beside each the list of its tiles.
    #[test]
    #[ignore]
    fn home_for_the_films() {
        let Ok(out) = std::env::var("HOME_OUT") else { return };
        let _look = violet::faceplate::look::hold_worn();
        let fonts = violet::Fonts::load();
        let listing: String = [("missions", "Missions"), ("music", "Music"), ("recorder", "Recorder"), ("store", "App Store"), ("osstore", "OS Store"), ("compass", "Compass"), ("calculator", "Calculator"), ("notes", "Notes"), ("arcade", "Arcade"), ("settings", "Settings"), ("ladybird", "Browser")]
            .iter()
            .map(|(n, t)| format!("{n}\t{t}\n"))
            .collect();
        for look in ["light", "dark"] {
            // (as the phone is dressed: Studio)
            let mut dress = violet::faceplate::look::PHONE_BASE.to_vec();
            dress.push(("appearance", look));
            violet::faceplate::look::wear(violet::faceplate::look::settings_from(&dress));
            let mut home = Home::new();
            let s = state(crate::ui::apps(&listing));
            home.arrange(&s.apps);
            let mut c = Canvas::new(violet::W, violet::H);
            let all = c.bounds();
            home.draw(&mut c, &fonts, &s, all);
            let raw: Vec<u8> = c.px.iter().flat_map(|p| (p | 0xff00_0000).to_le_bytes()).collect();
            std::fs::write(format!("{out}/home-{look}.raw"), raw).unwrap();
            std::fs::write(format!("{out}/home-{look}.txt"), list(&home, &s)).unwrap();
        }
    }

    /// The runtime draws an application's window as its tile when it is there: with the corner the
    /// list says, a circle (motion_draw.rs `CIRCLE`). So that nothing is seen to change as it
    /// lands, that has to be the corner Home draws.
    #[test]
    fn the_corner_the_list_says_is_the_one_that_is_drawn() {
        let _look = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::settings_from(violet::faceplate::look::PHONE_BASE));
        let fonts = violet::Fonts::load();
        let s = crate::pull::tests::state();
        let mut home = Home::new();
        home.arrange(&s.apps);
        let mut c = Canvas::new(violet::W, violet::H);
        let all = c.bounds();
        home.draw(&mut c, &fonts, &s, all);
        let (r, t) = (corner() as f32, home.tile_rect(0).unwrap());
        assert_eq!((t.width(), t.height()), (332, 332), "a tile of Studio");
        let at = |x: i32, y: i32| (c.px[y as usize * c.w + x as usize] & 255) as f32;
        let (ground, tone) = (at(t.x0 - 4, t.y0 + 166), at(t.x0 + 3, t.y0 + 100));
        assert!((ground - tone).abs() > 8.0, "{ground} {tone}");
        for row in [1, 4, 12, 20, 30, 45] {
            // how far in the tile begins there: what is not covered of the row's first pixels
            let drawn: f32 = (0..60).map(|x| (at(t.x0 + x, t.y0 + row) - tone) / (ground - tone)).sum();
            let up = r - row as f32 - 0.5;
            let circle = r - (r * r - up * up).sqrt();
            assert!((drawn - circle).abs() < 0.8, "row {row}: {drawn} for {circle}");
        }
    }

    #[test]
    fn home_tells_the_runtime_every_tile_of_an_application() {
        let _look = violet::faceplate::look::hold_worn();
        let mut home = Home::new();
        let listing: String = crate::ui::BUILT_IN.iter().map(|(n, t)| format!("{n}\t{t}\n")).collect();
        let mut s = crate::ui::State {
            now: None,
            apps: crate::ui::apps(&listing),
            running: Default::default(),
            pressed: None,
            notice: None,
            can_lock: false,
            shield: Default::default(),
            wifi: crate::ui::WifiStatus::Off,
            wifi_name: String::new(),
            wifi_joining: false,
            battery: -1,
            charging: false,
            listening: false,
            agent: Default::default(),
            setup: crate::ui::Setup::Ready,
            anim_tick: 0,
            row_scroll: [0; crate::ui::CATEGORY_COUNT],
            build: None,
            built: None,
            update: None,
            mac_offer: None,
            offer_sheet: None,
            changed: None,
        };
        s.apps.push(crate::ui::App { name: format!("{}community", crate::edit::SUGGEST), title: "Community".into() });
        home.arrange(&s.apps);
        let text = list(&home, &s);
        // (round 4: the ground's tone first, then a line a tile)
        let ground = format!("ground 0x{:08X}", violet::faceplate::look().ground.chassis | 0xff00_0000);
        assert_eq!(text.lines().next(), Some(ground.as_str()));
        let hex = ground.strip_prefix("ground 0x").unwrap();
        assert_eq!(u32::from_str_radix(hex, 16).ok(), Some(violet::faceplate::look().ground.chassis | 0xff00_0000));
        assert_eq!(text.lines().nth(1), Some(format!("corner {}", corner()).as_str()), "the tiles' corner second");
        let lines: Vec<&str> = text.lines().skip(2).collect();
        assert_eq!(lines.len(), s.apps.len() - 1, "no line for a suggestion: {text}");
        for (i, line) in lines.iter().enumerate() {
            let r = home.tile_rect(i).unwrap();
            assert_eq!(*line, format!("/apps/{} {} {} {} {}", s.apps[i].name, r.x0, r.y0, r.width(), r.height()));
        }
        // scrolled, the tiles are told where they are now
        home.scroll = 40.0;
        let moved = list(&home, &s);
        let first = home.tile_rect(0).unwrap();
        assert!(moved.lines().nth(2).unwrap().ends_with(&format!("{} {} {} {}", first.x0, first.y0, first.width(), first.height())));
        assert_ne!(moved, text);
    }

    #[test]
    fn scaled_in_same_run_matches_reference_pixel_by_pixel() {
        let ground = 0xff18_1818;
        let mut sprite = Canvas::new(120, 80);
        sprite.fill(sprite.bounds(), ground);
        sprite.round_rect(Rect::new(0, 0, 120, 80), 18.0, 0xffe8_e4dc);
        for y in 20..50 {
            for x in 30..90 {
                if (x + y) % 7 == 0 {
                    sprite.px[y * 120 + x] = 0xff22_55aa;
                }
            }
        }
        let rect = Rect::new(20, 30, 140, 110);
        let reference = |out: &mut Canvas, k: f32, clip: Rect| {
            let area = rect.intersect(out.bounds()).intersect(clip);
            let (w, h) = (sprite.w as i32, sprite.h as i32);
            let k = k.clamp(0.5, 1.0);
            let at = |d: i32, size: i32| -> i32 {
                let c = size as f32 / 2.0;
                (((d as f32 + 0.5 - c) / k + c - 0.5) * 256.0).round() as i32
            };
            let px = |sx: i32, sy: i32| -> u32 {
                if sx < 0 || sy < 0 || sx >= w || sy >= h { ground } else { sprite.px[(sy * w + sx) as usize] }
            };
            for y in area.y0..area.y1 {
                let fy = at(y - rect.y0, h);
                let (sy, wy) = (fy >> 8, (fy & 255) as u32);
                for x in area.x0..area.x1 {
                    let fx = at(x - rect.x0, w);
                    let (sx, wx) = (fx >> 8, (fx & 255) as u32);
                    let top = violet::canvas::mix_w(px(sx, sy), px(sx + 1, sy), wx);
                    let bot = violet::canvas::mix_w(px(sx, sy + 1), px(sx + 1, sy + 1), wx);
                    out.px[y as usize * out.w + x as usize] = violet::canvas::mix_w(top, bot, wy);
                }
            }
        };
        for k in [0.55, 0.85, 0.94, 0.975, 1.0] {
            for clip in [Rect::new(0, 0, 180, 160), Rect::new(35, 45, 125, 95)] {
                let mut fast = Canvas::new(180, 160);
                let mut ref_cv = Canvas::new(180, 160);
                scaled_in(&mut fast, &sprite, rect, k, ground, clip);
                reference(&mut ref_cv, k, clip);
                assert!(fast.px[..] == ref_cv.px[..], "mismatch at k={k} clip={clip:?}");
            }
        }
    }
}
