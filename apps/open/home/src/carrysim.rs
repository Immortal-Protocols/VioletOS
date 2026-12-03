//! A tile carried in edit mode, played through on the Mac as Home's own loop plays it (main.rs:
//! the touch's move and lift in edit mode, and edit mode's frame, step for step, without the
//! key at the foot, the bin, the glass and presenting): picked up, grown, carried over the
//! others so that they change places (every exchange starts a glide), held at the foot so that
//! Home scrolls under it, carried back up and let go with speed, coming down on the move spring
//! and put back into the still picture.
//!
//! Two uses: what each kind of frame costs (`carry_frame_time`, paced at sixty frames a second
//! as on the phone), and that the still picture edit mode keeps through all of it is the one
//! Home would draw anew (`the_still_picture_kept_while_carrying_is_homes_own`).
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use crate::{bento, carry, glide, tremble, ui, Drag};
use violet::{Canvas, Fonts, Rect, H, W};

pub struct Sim {
    pub home: bento::Home,
    pub s: ui::State,
    pub fonts: Fonts,
    pub cv: Canvas,
    pub stage: glide::Stage,
    pub gliding: Option<glide::Glide>,
    pub flat: Option<glide::Still>,
    pub was_flat: Option<glide::Still>,
    pub carry: Option<carry::Carry>,
    pub settling: Vec<carry::Carry>,
    drag: Option<Drag>,
    pub tiles: Rect,
    last: Instant,
    /// the frame's own clock: paced on the wall clock, or stepped (a frame every 16.667 ms)
    paced: bool,
    t0: Instant,
    frame_no: u32,
    /// what happened since the last frame, for the frame's name
    pub events: Vec<&'static str>,
    pub event_time: Duration,
    /// the pictures' own films held at their first frame (the tremble goes on)
    pub frozen: bool,
    /// each frame's share of the touch's work (an exchange starts its glide there)
    pub touch_parts: Vec<Duration>,
    /// the time each part of the frames took, all told, and how often it ran
    pub parts: BTreeMap<&'static str, (u32, Duration)>,
    /// how often edit mode's still picture was drawn anew, Home whole
    pub drawn_anew: u32,
    /// the exact way Home has scrolled under a carried tile (drawn on a whole device pixel)
    auto_scroll: Option<f32>,
}

fn part(parts: &mut BTreeMap<&'static str, (u32, Duration)>, name: &'static str, since: Instant) {
    let e = parts.entry(name).or_default();
    e.0 += 1;
    e.1 += since.elapsed();
}

pub fn apps() -> Vec<ui::App> {
    "music recorder calculator compass notes maps chess health pixels store settings arcade agent community fingerid bitchat"
        .split(' ')
        .map(|n| ui::App { name: n.into(), title: n.into() })
        .collect()
}

impl Sim {
    pub fn new(s: ui::State, paced: bool) -> Sim {
        let fonts = Fonts::faceplate();
        let mut home = bento::Home::new();
        home.layout = Default::default();
        home.editing = true;
        home.arrange(&s.apps);
        let tiles = Rect::new(0, violet::faceplate::px(bento::FIELD_Y), W as i32, H as i32);
        let now = Instant::now();
        Sim {
            home, s, fonts, cv: Canvas::new(W, H), stage: Default::default(), gliding: None, flat: None, was_flat: None, carry: None,
            settling: Vec::new(), drag: None, tiles, last: now, paced, t0: now, frame_no: 0, events: Vec::new(), event_time: Duration::ZERO, frozen: false, touch_parts: Vec::new(), parts: BTreeMap::new(), drawn_anew: 0,
            auto_scroll: None,
        }
    }

    /// The time of the next frame: waited for when paced.
    pub fn clock(&mut self) -> Instant {
        let due = self.t0 + Duration::from_micros(16_667 * self.frame_no as u64);
        if self.paced {
            let now = Instant::now();
            if due > now {
                std::thread::sleep(due - now);
            }
            Instant::now()
        } else {
            due
        }
    }

    /// Edit mode begins with the long press (main.rs): Home at rest is on the screen (drawn
    /// whole, its glass over the top) and edit mode's still picture is made from it, the key
    /// at the foot drawn over it. What that took.
    pub fn enter(&mut self) -> Duration {
        self.home.editing = false;
        let all = self.cv.bounds();
        self.home.draw(&mut self.cv, &self.fonts, &self.s, all);
        crate::glaze(&mut self.cv, all, &self.home, &self.s);
        let began = Instant::now();
        crate::drop_still(&mut self.flat, &mut self.stage);
        self.flat = Some(crate::enter_edit(&mut self.cv, &mut self.home, &self.s, &self.fonts, &mut self.stage, &[], self.tiles));
        self.home.draw_done(&mut self.cv);
        crate::glaze(&mut self.cv, all, &self.home, &self.s);
        began.elapsed()
    }

    /// Done (main.rs, TOUCH_UP in edit mode that ends it): a glide under way ends at once, the
    /// tiles drawn apart are put in their places and Home at rest is made from the still
    /// picture (or, if it does not fit, drawn whole). Whether it was made from the still
    /// picture, and what it took.
    pub fn done(&mut self) -> (bool, Duration) {
        let began = Instant::now();
        let (home, s, tiles) = (&mut self.home, &self.s, self.tiles);
        home.editing = false;
        home.lifted = None;
        self.drag = None;
        let mut left = match self.gliding.take() {
            Some(g) => {
                crate::drop_still(&mut self.flat, &mut self.stage);
                g.finish(&mut self.stage, home, s, tiles)
            }
            None => self.flat.take(),
        };
        for cr in self.carry.take().into_iter().chain(self.settling.drain(..)) {
            crate::fold_carry(cr, home, s, &mut None, &mut left, &mut self.stage, tiles);
        }
        home.apart.clear();
        home.arrange(&s.apps);
        let made = match left.filter(|st| crate::still_fits(st, home, s, tiles)) {
            Some(st) => {
                crate::leave_edit(&mut self.cv, home, s, &self.fonts, &st, tiles);
                self.stage.keep_screen(st.canvas);
                true
            }
            None => {
                let all = self.cv.bounds();
                crate::unblur(&mut self.cv);
                home.draw(&mut self.cv, &self.fonts, s, all);
                false
            }
        };
        let all = self.cv.bounds();
        crate::glaze(&mut self.cv, all, home, s);
        (made, began.elapsed())
    }

    /// The finger comes down (main.rs, TOUCH_DOWN in edit mode).
    pub fn down(&mut self, x: i32, y: i32) {
        let now = self.clock();
        let tile = self.home.hit(&self.s.apps, x, y).filter(|&i| i < self.s.apps.len());
        let t_us = now.duration_since(self.t0).as_micros() as u64 + 1_000_000;
        self.drag = Some(Drag { began: now, grab_offset: None, exchanged: None, tile, start_x: x, start_y: y, start_scroll: self.home.scroll, search_pull: None,
            search_pull_blocked: true, stretch: false, trail: carry::Trail::new(x, y, t_us), at: (x, y), moved: false });
    }

    /// The finger moves, past the slop (main.rs, TOUCH_MOVE in edit mode).
    pub fn moved(&mut self, x: i32, y: i32) {
        let now = self.clock();
        let began = Instant::now();
        let t_us = now.duration_since(self.t0).as_micros() as u64 + 1_000_000;
        let Some(d) = self.drag.as_mut() else { return };
        d.trail.push(x, y, t_us);
        d.at = (x, y);
        d.moved = true;
        let Some(mut i) = d.tile.filter(|&i| i < self.s.apps.len()) else { return };
        let (home, s) = (&mut self.home, &mut self.s);
        if home.lifted.is_none() {
            self.events.push("pick-up");
            let name = s.apps[i].name.clone();
            let Some(cell) = home.tile_rect(i) else { return };
            if let Some(old) = self.carry.take() {
                crate::fold_carry(old, home, s, &mut self.gliding, &mut self.flat, &mut self.stage, self.tiles);
            }
            let Some(sprite) = crate::lift(home, s, &mut self.flat, &mut self.gliding, &mut self.stage, i, cell, self.tiles) else { return };
            let drawn = self.gliding.as_ref().and_then(|g| g.rects(home, s, now).get(&name).copied()).filter(|r| (r.width(), r.height()) == (cell.width(), cell.height())).unwrap_or(cell);
            let (lw, lh) = carry::lifted_size(sprite.w, sprite.h);
            let mut cr = carry::Carry::pick(name.clone(), sprite, (drawn.x0, drawn.y0), (x - drawn.x0, y - drawn.y0), now);
            cr.give_room(self.stage.canvas(lw, lh));
            self.carry = Some(cr);
            if !home.is_apart(&name) {
                home.apart.push(name);
            }
            i = d.tile.unwrap();
        }
        let Some(cr) = self.carry.as_mut() else { return };
        cr.follow(x, y);
        let grab = cr.grab;
        d.grab_offset = Some(grab);
        home.lifted = Some((s.apps[i].name.clone(), x - grab.0, y - grab.1));
        home.over_remove = bento::Home::over_remove_key(x, y);
        if !home.over_remove {
            let was = d.tile;
            crate::exchange(home, s, d, grab, &self.fonts, &mut self.stage, &mut self.gliding, &mut self.flat, &mut self.was_flat, now);
            if d.tile != was {
                self.events.push("exchange");
            }
        }
        self.event_time += began.elapsed();
    }

    /// The finger lifts (main.rs, TOUCH_UP in edit mode, not over the bin).
    pub fn up(&mut self, x: i32, y: i32) {
        let now = self.clock();
        let began = Instant::now();
        let t_us = now.duration_since(self.t0).as_micros() as u64 + 1_000_000;
        let lifted = self.home.lifted.take();
        let mut d = self.drag.take();
        if let Some((id, _, _)) = lifted {
            self.home.over_remove = false;
            let velocity = d.as_mut().map_or((0.0, 0.0), |d| d.trail.release(x, y, t_us));
            match (self.carry.as_mut().filter(|cr| cr.name == id), self.s.apps.iter().position(|a| a.name == id).and_then(|i| self.home.tile_rect(i))) {
                (Some(cr), Some(cell)) => {
                    cr.follow(x, y);
                    cr.land(cell, velocity, now);
                }
                _ => crate::drop_carry(&mut self.carry, &mut self.home, &mut self.flat, &mut self.stage),
            }
            self.events.push("let go");
        }
        self.event_time += began.elapsed();
    }

    /// One frame of edit mode (main.rs, `if home.editing && …`): what it was, and what it took
    /// (the touch's work since the last frame included).
    pub fn frame(&mut self) -> (&'static str, Duration) {
        let now = self.clock();
        self.frame_no += 1;
        let drawing = Instant::now();
        let dt = now.saturating_duration_since(self.last).as_secs_f32().min(0.05);
        self.last = now;
        let (home, s, tiles) = (&mut self.home, &mut self.s, self.tiles);
        let t_ms = now.duration_since(self.t0).as_secs_f64() * 1000.0;
        if !self.frozen {
            home.motion_ms = t_ms;
        }
        let mut kind = None;
        let mut shown = tiles;
        if home.lifted.is_none() || self.drag.is_none() {
            self.auto_scroll = None;
        }
        if let (Some(cr), Some(d)) = (self.carry.as_mut().filter(|_| home.lifted.is_some()), self.drag.as_mut()) {
            let depth = if home.over_remove { 0.0 } else { carry::scroll_depth(d.at.1) };
            let by = cr.scroll_by(depth, dt, now);
            if by != 0.0 {
                let was = home.scroll;
                // (as main.rs: the exact way kept, Home drawn on its whole device pixel)
                let max = home.max_scroll();
                let exact = (self.auto_scroll.unwrap_or(was) + by).clamp(0.0, max);
                self.auto_scroll = Some(exact);
                home.scroll = bento::snap_within(exact, max);
                if (by < 0.0 && exact <= 0.0) || (by > 0.0 && exact >= max) {
                    cr.stop_scrolling();
                }
                let shift = violet::faceplate::px(home.scroll) - violet::faceplate::px(was);
                if shift != 0 {
                    kind = Some("scrolling under it");
                    let t = Instant::now();
                    if let Some(st) = self.flat.as_mut() {
                        crate::shift_still(st, shift, home, s, &self.fonts, tiles);
                        part(&mut self.parts, "scrolling: the still picture moved, a strip drawn", t);
                    }
                    let t = Instant::now();
                    if let Some(g) = self.gliding.as_mut() {
                        g.shift(-shift, home, s, &self.fonts, &mut self.stage, tiles, now);
                        part(&mut self.parts, "scrolling: the glide moved", t);
                    }
                    let t = Instant::now();
                    let band = Rect::new(0, 0, W as i32, tiles.y0);
                    home.still = true;
                    home.draw(&mut self.cv, &self.fonts, s, band);
                    home.still = false;
                    shown = shown.union(band);
                    part(&mut self.parts, "scrolling: the rows above the tiles", t);
                    let t = Instant::now();
                    let grab = cr.grab;
                    let was = d.tile;
                    crate::exchange(home, s, d, grab, &self.fonts, &mut self.stage, &mut self.gliding, &mut self.flat, &mut self.was_flat, now);
                    if d.tile != was {
                        self.events.push("exchange");
                        part(&mut self.parts, "an exchange (its glide begins)", t);
                    }
                }
            }
        }
        let cell_of = |home: &bento::Home, name: &str| s.apps.iter().position(|a| a.name == name).and_then(|i| home.tile_rect(i));
        let mut k = 0;
        while k < self.settling.len() {
            match cell_of(home, &self.settling[k].name) {
                Some(_) if self.settling[k].landing() && !self.settling[k].step(now) => k += 1,
                Some(_) => {
                    let cr = self.settling.remove(k);
                    crate::fold_carry(cr, home, s, &mut self.gliding, &mut self.flat, &mut self.stage, tiles);
                }
                None => {
                    let cr = self.settling.remove(k);
                    home.apart.retain(|n| *n != cr.name);
                    self.flat = None;
                }
            }
        }
        let mut carried = None;
        if let Some(name) = self.carry.as_ref().map(|cr| cr.name.clone()) {
            match cell_of(home, &name) {
                Some(cell) => {
                    if self.carry.as_mut().is_some_and(|cr| cr.step(now)) {
                        if let Some(cr) = self.carry.take() {
                            crate::fold_carry(cr, home, s, &mut self.gliding, &mut self.flat, &mut self.stage, tiles);
                            self.events.push("put back");
                        }
                    } else {
                        carried = Some(cell);
                    }
                }
                None => crate::drop_carry(&mut self.carry, home, &mut self.flat, &mut self.stage),
            }
        }
        let phases = home.phases_of(&s.apps);
        let t = Instant::now();
        if let Some(g) = self.gliding.as_mut() {
            kind = kind.or(Some("gliding"));
            if let Some(still) = g.frame(&mut self.cv, &mut self.stage, home, s, tiles, &phases, t_ms, now) {
                self.flat = Some(still);
                self.gliding = None;
                kind = Some("glide's last frame");
            }
        } else {
            if self.flat.is_none() {
                kind = Some("still picture drawn anew");
                self.drawn_anew += 1;
                let mut still = self.was_flat.take().map(|f| f.canvas).filter(|c| c.w == W && c.h == H).unwrap_or_else(|| Canvas::new(W, H));
                home.still = true;
                home.draw(&mut still, &self.fonts, s, tiles);
                home.still = false;
                self.flat = Some(glide::Still { canvas: still, rects: home.rects(&s.apps) });
            }
            if let Some(still) = self.flat.as_ref() {
                let mut rects = vec![Rect::new(0, 0, 0, 0); phases.iter().map(|p| p + 1).max().unwrap_or(0)];
                for (i, app) in s.apps.iter().enumerate() {
                    if home.gone.as_deref() == Some(app.name.as_str()) || home.is_apart(&app.name) {
                        continue;
                    }
                    if let (Some(r), Some(&p)) = (home.tile_rect(i), phases.get(i)) {
                        rects[p] = r;
                    }
                }
                tremble::compose(&mut self.cv, &still.canvas, &rects, tiles, t_ms, violet::faceplate::g().chassis);
            }
        }
        part(&mut self.parts, if self.gliding.is_some() { "a glide's frame" } else { "the tremble" }, t);
        let t = Instant::now();
        let ground = violet::faceplate::g().chassis;
        for cr in self.settling.iter_mut() {
            if let Some(cell) = cell_of(home, &cr.name) {
                cr.draw(&mut self.cv, cell, tiles, ground, now);
            }
        }
        if let (Some(cr), Some(cell)) = (self.carry.as_mut(), carried) {
            let growing = cr.size(now) != 1.0 && cr.size(now) != carry::LIFT;
            cr.draw(&mut self.cv, cell, tiles, ground, now);
            kind = kind.or(Some(if cr.landing() { "coming down" } else if growing { "carried, growing" } else { "carried" }));
        }
        part(&mut self.parts, "the carried tile", t);
        home.draw_done(&mut self.cv);
        // (the glass over the top, as `show` lays it before presenting)
        let t = Instant::now();
        if crate::glaze(&mut self.cv, shown, home, s) != shown {
            part(&mut self.parts, "the glass over the top", t);
        }
        let touch = std::mem::take(&mut self.event_time);
        if self.events.contains(&"exchange") {
            self.parts.entry("an exchange, in the touch").or_default().1 += touch;
            self.parts.entry("an exchange, in the touch").or_default().0 += 1;
        }
        self.touch_parts.push(touch);
        let took = drawing.elapsed() + touch;
        let events = std::mem::take(&mut self.events);
        let kind = if events.contains(&"exchange") {
            "exchange (a glide begins)"
        } else if events.contains(&"pick-up") {
            "picked up"
        } else if events.contains(&"put back") {
            "put back in the still picture"
        } else {
            kind.unwrap_or("trembling")
        };
        (kind, took)
    }

    /// Edit mode's still picture as Home would draw it anew now, within the tiles' part.
    pub fn still_anew(&mut self) -> Canvas {
        let mut c = Canvas::new(W, H);
        self.home.still = true;
        self.home.draw(&mut c, &self.fonts, &self.s, self.tiles);
        self.home.still = false;
        c
    }
}

/// The finger's way, as (x, y) one a frame, a move each half frame; `None`: let go.
pub fn path(sim: &Sim) -> Vec<Vec<(i32, i32)>> {
    let mid = |i: usize| {
        let r = sim.home.tile_rect(i).unwrap();
        ((r.x0 + r.x1) / 2, (r.y0 + r.y1) / 2)
    };
    let mut way: Vec<Vec<(i32, i32)>> = Vec::new();
    let mut at = mid(1);
    let mut go = |way: &mut Vec<Vec<(i32, i32)>>, to: (i32, i32), frames: usize, hold: usize| {
        let from = at;
        for f in 0..frames {
            let k = |n: usize| (n as f32 / (2 * frames) as f32).min(1.0);
            let p = |n: usize| (from.0 + ((to.0 - from.0) as f32 * k(n)) as i32, from.1 + ((to.1 - from.1) as f32 * k(n)) as i32);
            way.push(vec![p(2 * f + 1), p(2 * f + 2)]);
        }
        for _ in 0..hold {
            way.push(vec![to]);
        }
        at = to;
    };
    // picked up past the slop, and held while it grows
    let start = mid(1);
    go(&mut way, (start.0 + 12, start.1 + 12), 2, 12);
    // over the others: they make room (each exchange a glide)
    for &(target, frames, hold) in &[(4usize, 24usize, 24usize), (6, 20, 30), (2, 16, 20), (0, 16, 40)] {
        go(&mut way, mid(target), frames, hold);
    }
    // to the foot (not the key's middle): Home scrolls under it
    go(&mut way, (160, H as i32 - 30), 20, 70);
    // back up, held, and let go moving
    go(&mut way, (200, 700), 18, 45);
    go(&mut way, (260, 640), 3, 0);
    way
}

/// Play it all; each frame's kind and time.
pub fn play(sim: &mut Sim, mut each: impl FnMut(&mut Sim, &'static str)) -> Vec<(&'static str, Duration)> {
    // edit mode begins: its still picture made from Home at rest on the screen
    let mut out = Vec::new();
    let took = sim.enter();
    out.push(("edit mode begins (the long press)", took));
    sim.touch_parts.push(Duration::ZERO);
    let way = path(sim);
    let start = {
        let r = sim.home.tile_rect(1).unwrap();
        ((r.x0 + r.x1) / 2, (r.y0 + r.y1) / 2)
    };
    sim.down(start.0, start.1);
    let mut last = start;
    for moves in way {
        for &(x, y) in &moves {
            sim.moved(x, y);
            last = (x, y);
        }
        let (kind, took) = sim.frame();
        each(sim, kind);
        out.push((kind, took));
    }
    sim.up(last.0, last.1);
    for _ in 0..50 {
        let (kind, took) = sim.frame();
        each(sim, kind);
        out.push((kind, took));
    }
    out
}

/// By kind of frame: how many, the mean, the median, the 95th percentile and the most (ms).
pub fn report(frames: &[(&'static str, Duration)]) -> BTreeMap<&'static str, (usize, f64, f64, f64, f64)> {
    let mut by: BTreeMap<&'static str, Vec<f64>> = BTreeMap::new();
    for &(kind, took) in frames {
        by.entry(kind).or_default().push(took.as_secs_f64() * 1000.0);
    }
    by.into_iter()
        .map(|(kind, mut ms)| {
            ms.sort_by(f64::total_cmp);
            let at = |q: f64| ms[((ms.len() - 1) as f64 * q).round() as usize];
            (kind, (ms.len(), ms.iter().sum::<f64>() / ms.len() as f64, at(0.5), at(0.95), at(1.0)))
        })
        .collect()
}

/// The pixels of `kept` within `area` that are not `anew`'s: one that lies between `anew`'s
/// pixel and the one above or below it, every channel within 8, is its own (a picture moved by
/// whole pixels while Home scrolled by fractions of one, its print a fraction off).
pub fn unlike(kept: &Canvas, anew: &Canvas, area: Rect) -> (usize, Option<(i32, i32)>) {
    let ch = |p: u32, s: u32| ((p >> s) & 0xff) as i32;
    let mut wrong = 0;
    let mut first = None;
    for y in area.y0..area.y1 {
        for x in area.x0..area.x1 {
            let k = kept.get(x, y);
            let a = anew.get(x, y);
            if k == a {
                continue;
            }
            let near = [a, anew.get(x, (y - 1).max(area.y0)), anew.get(x, (y + 1).min(area.y1 - 1))];
            let fits = [0, 8, 16].iter().all(|&s| {
                let (lo, hi) = near.iter().fold((255, 0), |(lo, hi), &p| (ch(p, s).min(lo), ch(p, s).max(hi)));
                ch(k, s) >= lo - 8 && ch(k, s) <= hi + 8
            });
            if !fits {
                wrong += 1;
                first.get_or_insert((x, y));
            }
        }
    }
    (wrong, first)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What carrying a tile costs on the Mac, by the kind of frame:
    /// `cargo test -p home --release -- --ignored --nocapture carry_frame_time`.
    #[test]
    #[ignore]
    fn carry_frame_time() {
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
        // stepped: the frames one after another (the processor kept busy, steady numbers);
        // paced: sixty a second on the wall clock, as on the phone (the processor rests between)
        for paced in [false, true] {
            let mut s = crate::preview::state(0);
            s.apps = apps();
            let mut sim = Sim::new(s, paced);
            println!("{}: max scroll {:.0}, {} tiles", if paced { "paced" } else { "stepped" }, sim.home.max_scroll(), sim.s.apps.len());
            // (the canvases edit mode wants, made ahead while Home was at rest, as on the phone)
            let sizes: Vec<(usize, usize)> = (0..sim.s.apps.len()).map(|i| sim.home.tile_rect(i).unwrap()).map(|r| (r.width() as usize, r.height() as usize)).collect();
            while !sim.stage.prepare(&sizes) {}
            let mut frames = play(&mut sim, |_, _| {});
            let (made, took) = sim.done();
            assert!(made);
            frames.push(("Done", took));
            sim.touch_parts.push(Duration::ZERO);
            let mut all = 0.0f64;
            for (kind, (n, mean, median, p95, most)) in report(&frames) {
                let touch: Vec<f64> = frames.iter().zip(&sim.touch_parts[..]).filter(|(f, _)| f.0 == kind).map(|(_, t)| t.as_secs_f64() * 1000.0).collect();
                let touch = touch.iter().sum::<f64>() / touch.len().max(1) as f64;
                println!("  {kind:32} {n:4} frames: mean {mean:5.2}, median {median:5.2}, 95% {p95:5.2}, most {most:5.2} ms (the touch's part {touch:4.2})");
                all = all.max(most);
            }
            for (name, (n, took)) in &sim.parts {
                println!("    {name:52} {n:4} times, {:5.3} ms each", took.as_secs_f64() * 1000.0 / *n as f64);
            }
            let mean = frames.iter().map(|f| f.1.as_secs_f64()).sum::<f64>() * 1000.0 / frames.len() as f64;
            println!("  every frame: {mean:.2} ms on average, {all:.2} ms at most");
        }
        // a tile cut off by the foot of the glass, picked up and let go
        let mut s = crate::preview::state(0);
        s.apps = apps();
        let mut sim = Sim::new(s, false);
        sim.frame();
        let foot = H as i32;
        let i = (0..sim.s.apps.len()).find(|&i| sim.home.tile_rect(i).is_some_and(|r| r.y0 < foot - 60 && r.y1 > foot)).unwrap();
        let cell = sim.home.tile_rect(i).unwrap();
        let at = ((cell.x0 + cell.x1) / 2, foot - 40);
        sim.down(at.0, at.1);
        sim.moved(at.0 + 14, at.1);
        let mut times = Vec::new();
        for f in 0..40 {
            if f == 20 {
                sim.up(at.0 + 14, at.1);
            }
            let (kind, took) = sim.frame();
            times.push(format!("{kind} {:.2}", took.as_secs_f64() * 1000.0));
        }
        println!("a tile cut off at the foot ({}×{}), picked up, held, let go (ms): {}", cell.width(), cell.height(), times[..12].join(", "));
        println!("  … let go: {}", times[20..].join(", "));
        for (name, (n, took)) in &sim.parts {
            println!("    {name:52} {n:4} times, {:5.3} ms each", took.as_secs_f64() * 1000.0 / *n as f64);
        }
    }

    /// What edit mode's beginning (the long press) and its end (Done) cost on the Mac, before
    /// (Home drawn whole for the screen and again for the still picture; Home drawn whole at
    /// Done) and now (made from the screen and from the still picture), Home at rest and
    /// scrolled, with the glass laid as `show` lays it:
    /// `cargo test -p home --release -- --ignored --nocapture edit_entry_frame_time`.
    #[test]
    #[ignore]
    fn edit_entry_frame_time() {
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
        let ms = |d: Duration| d.as_secs_f64() * 1000.0;
        let stats = |v: &[f64]| (v.iter().sum::<f64>() / v.len() as f64, v.iter().cloned().fold(0.0, f64::max), v[0]);
        for scroll in [0.0f32, 37.5] {
            let mut sim = sim();
            sim.frozen = false;
            sim.home.scroll = scroll;
            let all = sim.cv.bounds();
            let tiles = sim.tiles;
            let (mut old_in, mut new_in, mut old_out, mut new_out) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
            let mut old_still = Canvas::new(W, H);
            for _ in 0..40 {
                // Home at rest on the screen
                sim.home.editing = false;
                sim.home.draw(&mut sim.cv, &sim.fonts, &sim.s, all);
                crate::glaze(&mut sim.cv, all, &sim.home, &sim.s);
                // before: Home drawn whole in edit mode, shown; its still picture drawn whole
                let t = Instant::now();
                sim.home.editing = true;
                crate::unblur(&mut sim.cv);
                sim.home.draw(&mut sim.cv, &sim.fonts, &sim.s, all);
                crate::glaze(&mut sim.cv, all, &sim.home, &sim.s);
                sim.home.still = true;
                sim.home.draw(&mut old_still, &sim.fonts, &sim.s, tiles);
                sim.home.still = false;
                old_in.push(ms(t.elapsed()));
                // now
                sim.home.editing = false;
                sim.home.draw(&mut sim.cv, &sim.fonts, &sim.s, all);
                crate::glaze(&mut sim.cv, all, &sim.home, &sim.s);
                new_in.push(ms(sim.enter()));
                // Done, before: Home drawn whole
                let t = Instant::now();
                sim.home.editing = false;
                crate::unblur(&mut sim.cv);
                sim.home.draw(&mut sim.cv, &sim.fonts, &sim.s, all);
                crate::glaze(&mut sim.cv, all, &sim.home, &sim.s);
                old_out.push(ms(t.elapsed()));
                // now (from the still picture the long press made)
                sim.home.editing = true;
                let (made, took) = sim.done();
                assert!(made);
                new_out.push(ms(took));
            }
            for (name, v) in [("edit mode begins, before (Home whole twice)", &old_in), ("edit mode begins, now (from the screen)", &new_in), ("Done, before (Home whole)", &old_out), ("Done, now (from the still picture)", &new_out)] {
                let (mean, most, first) = stats(v);
                println!("scrolled {scroll:4}: {name:44} mean {mean:5.2} ms, most {most:5.2}, the first {first:5.2}");
            }
        }
        // a frame of edit mode at rest, by its parts (as main.rs draws it)
        let mut sim = sim();
        sim.frozen = false;
        sim.enter();
        sim.home.foot.place(true);
        let phases = sim.home.phases_of(&sim.s.apps);
        let mut rects = vec![Rect::new(0, 0, 0, 0); phases.len()];
        for (i, p) in phases.iter().enumerate() {
            rects[*p] = sim.home.tile_rect(i).unwrap();
        }
        let (mut tremble, mut key) = (Vec::new(), Vec::new());
        for f in 0..120 {
            let t = Instant::now();
            tremble::compose(&mut sim.cv, &sim.flat.as_ref().unwrap().canvas, &rects, sim.tiles, f as f64 * 16.7, violet::faceplate::g().chassis);
            tremble.push(ms(t.elapsed()));
            let t = Instant::now();
            sim.home.draw_done(&mut sim.cv);
            key.push(ms(t.elapsed()));
        }
        println!("a frame of edit mode at rest: the tremble {:.3} ms, the key at the foot {:.3} ms", stats(&tremble).0, stats(&key).0);
        let t = Instant::now();
        for _ in 0..10 {
            std::hint::black_box(Canvas::new(W, H));
        }
        println!("a canvas of the screen's size made (fresh memory): {:.2} ms", ms(t.elapsed()) / 10.0);
    }

    /// The first long press of a Home that has only been at rest (run alone, in a process of
    /// its own: what is cached from drawing Home at rest is all there is):
    /// `cargo test -p home --release -- --ignored --nocapture --exact carrysim::tests::the_first_long_press`.
    #[test]
    #[ignore]
    fn the_first_long_press() {
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
        let ms = |d: Duration| d.as_secs_f64() * 1000.0;
        let way = std::env::var("WAY").unwrap_or_default();
        let mut sim = sim();
        sim.frozen = false;
        let all = sim.cv.bounds();
        sim.home.editing = false;
        for _ in 0..3 {
            sim.home.draw(&mut sim.cv, &sim.fonts, &sim.s, all);
        }
        let t = Instant::now();
        sim.home.draw(&mut sim.cv, &sim.fonts, &sim.s, all);
        println!("Home at rest drawn whole (warm): {:.2} ms", ms(t.elapsed()));
        crate::glaze(&mut sim.cv, all, &sim.home, &sim.s);
        if way == "before" {
            let t = Instant::now();
            sim.home.editing = true;
            sim.home.draw(&mut sim.cv, &sim.fonts, &sim.s, all);
            let a = ms(t.elapsed());
            let mut still = Canvas::new(W, H);
            let t = Instant::now();
            sim.home.still = true;
            sim.home.draw(&mut still, &sim.fonts, &sim.s, sim.tiles);
            sim.home.still = false;
            println!("before: the first long press: Home whole in edit mode {a:.2} ms, its still picture whole {:.2} ms", ms(t.elapsed()));
        } else {
            let mut prepared = 0;
            let sizes: Vec<(usize, usize)> = (0..sim.s.apps.len()).map(|i| sim.home.tile_rect(i).unwrap()).map(|r| (r.width() as usize, r.height() as usize)).collect();
            while !sim.stage.prepare(&sizes) {
                prepared += 1;
            }
            let t = Instant::now();
            let st = crate::enter_edit(&mut sim.cv, &mut sim.home, &sim.s, &sim.fonts, &mut sim.stage, &[], sim.tiles);
            sim.home.draw_done(&mut sim.cv);
            println!("now: the first long press, from the screen: {:.2} ms ({prepared} canvases made ahead)", ms(t.elapsed()));
            let t = Instant::now();
            crate::leave_edit(&mut sim.cv, &mut sim.home, &sim.s, &sim.fonts, &st, sim.tiles);
            println!("now: the first Done, from the still picture: {:.2} ms", ms(t.elapsed()));
        }
    }

    /// The still picture edit mode keeps while a tile is carried (taken out where the tile
    /// was, moved and drawn in strips as Home scrolls under it, handed on through every glide,
    /// the tile put back where it came down) is, wherever it is used, the picture Home draws
    /// anew; and every kind of frame was met.
    #[test]
    fn the_still_picture_kept_while_carrying_is_homes_own() {
        let _look = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
        let mut s = crate::preview::state(0);
        s.apps = apps();
        // (no film running: a tile drawn at two moments is the same tile)
        s.running.clear();
        let mut sim = Sim::new(s, false);
        sim.frozen = true;
        assert!(sim.home.max_scroll() > 40.0, "Home scrolls under the tile: {}", sim.home.max_scroll());
        let mut checked = 0;
        let mut kinds = std::collections::BTreeSet::new();
        play(&mut sim, |sim, kind| {
            kinds.insert(kind);
            if sim.gliding.is_some() {
                return;
            }
            let anew = sim.still_anew();
            let Some(still) = sim.flat.as_ref() else { return };
            let t = sim.tiles;
            let (wrong, first) = unlike(&still.canvas, &anew, t);
            assert_eq!(wrong, 0, "{kind}: {wrong} pixels of the still picture are not Home's, the first at {first:?}");
            checked += 1;
        });
        assert!(checked > 100, "{checked}");
        for kind in ["picked up", "carried", "exchange (a glide begins)", "gliding", "glide's last frame", "scrolling under it", "coming down", "put back in the still picture"] {
            assert!(kinds.contains(kind), "no frame {kind}: {kinds:?}");
        }
        assert_eq!(sim.drawn_anew, 0, "Home was drawn whole as edit mode began or while the tile was carried");
        assert!(sim.carry.is_none() && sim.home.apart.is_empty());
    }

    fn first_unlike(a: &Canvas, b: &Canvas, area: Rect) -> Option<(i32, i32, u32, u32)> {
        (area.y0..area.y1).flat_map(|y| (area.x0..area.x1).map(move |x| (x, y))).find(|&(x, y)| a.get(x, y) != b.get(x, y)).map(|(x, y)| (x, y, a.get(x, y), b.get(x, y)))
    }

    /// Home drawn whole as it is now (`editing` or at rest), without the key at the foot.
    fn whole(sim: &mut Sim, editing: bool) -> Canvas {
        let mut c = Canvas::new(W, H);
        let was = sim.home.editing;
        sim.home.editing = editing;
        sim.home.still = true;
        let all = c.bounds();
        sim.home.draw(&mut c, &sim.fonts, &sim.s, all);
        sim.home.still = false;
        sim.home.editing = was;
        c
    }

    fn sim() -> Sim {
        let mut s = crate::preview::state(0);
        s.apps = apps();
        let mut sim = Sim::new(s, false);
        sim.frozen = true;
        sim
    }

    /// The long press: edit mode's still picture made from Home at rest as it stands on the
    /// screen (with the glass over the top, Home scrolled) is, pixel for pixel, the one Home
    /// draws anew, and so is the screen; Done straight after: the screen is Home at rest, as
    /// Home draws it whole. Neither draws Home whole.
    #[test]
    fn edit_mode_begins_from_home_at_rest_on_the_screen_and_ends_in_it_again() {
        let _look = violet::faceplate::look::hold_worn();
        for settings in [vec![], vec![("searchBar", "always"), ("topEdge", "frost")]] {
            violet::faceplate::look::wear(violet::faceplate::look::settings_from(&settings));
            for scroll in [0.0, 37.5] {
                let mut sim = sim();
                sim.home.scroll = scroll;
                sim.enter();
                assert!(sim.home.editing);
                let anew = sim.still_anew();
                let tiles = sim.tiles;
                assert_eq!(first_unlike(&sim.flat.as_ref().unwrap().canvas, &anew, tiles), None, "{settings:?} at {scroll}: the still picture");
                crate::unblur(&mut sim.cv);
                let edit = whole(&mut sim, true);
                let all = sim.cv.bounds();
                // (the screen: edit mode's Home, the key at the foot over it where it is)
                let mut with_key = edit;
                sim.home.draw_done(&mut with_key);
                assert_eq!(first_unlike(&sim.cv, &with_key, all), None, "{settings:?} at {scroll}: the screen in edit mode");
                let (made, _) = sim.done();
                assert!(made, "Done drew Home whole");
                assert!(!sim.home.editing);
                crate::unblur(&mut sim.cv);
                let rest = whole(&mut sim, false);
                assert_eq!(first_unlike(&sim.cv, &rest, all), None, "{settings:?} at {scroll}: the screen after Done");
                assert_eq!(sim.drawn_anew, 0);
            }
        }
    }

    /// Done at any moment of a carry (a tile held, the others gliding, Home scrolled under it,
    /// a tile coming down, all at rest): Home at rest made from edit mode's still picture, the
    /// glide ended at once and the tiles drawn apart put in their places, is Home drawn whole.
    #[test]
    fn done_at_any_moment_of_a_carry_is_home_at_rest_without_drawing_it_whole() {
        let _look = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
        // the kinds of frame, in a carry played through
        let mut dry = sim();
        let kinds: Vec<&str> = play(&mut dry, |_, _| {}).into_iter().map(|f| f.0).collect();
        let mut stops = Vec::new();
        for kind in ["carried, growing", "carried", "exchange (a glide begins)", "gliding", "scrolling under it", "coming down", "put back in the still picture"] {
            let at = kinds.iter().position(|k| *k == kind).unwrap_or_else(|| panic!("no frame {kind}"));
            stops.push((kind, at));
        }
        stops.push(("at rest", kinds.len()));
        for (kind, at) in stops {
            let mut sim = sim();
            sim.enter();
            let way = path(&sim);
            let start = { let r = sim.home.tile_rect(1).unwrap(); ((r.x0 + r.x1) / 2, (r.y0 + r.y1) / 2) };
            sim.down(start.0, start.1);
            let mut last = start;
            let mut n = 1;
            for moves in way {
                if n >= at {
                    break;
                }
                for &(x, y) in &moves {
                    sim.moved(x, y);
                    last = (x, y);
                }
                sim.frame();
                n += 1;
            }
            if n < at {
                sim.up(last.0, last.1);
                while n < at {
                    sim.frame();
                    n += 1;
                }
            }
            let (made, took) = sim.done();
            assert!(made, "{kind}: Home was drawn whole at Done");
            crate::unblur(&mut sim.cv);
            let rest = whole(&mut sim, false);
            let all = sim.cv.bounds();
            if sim.home.scroll == 0.0 {
                assert_eq!(first_unlike(&sim.cv, &rest, all), None, "{kind}: the screen after Done ({:.2} ms)", took.as_secs_f64() * 1000.0);
            } else {
                // (Home scrolled under the tile by fractions of a pixel, the still picture moved
                // by whole ones: its print a fraction off, as Home's own scrolling has it)
                let (wrong, first) = unlike(&sim.cv, &rest, all);
                assert_eq!(wrong, 0, "{kind}: the screen after Done, the first unlike at {first:?}");
            }
        }
    }

    /// A tile taken hold of while another still goes into the bin, its gap not yet closing: the
    /// others close it on edit mode's curve from where they stand (they were drawn whole in
    /// their new places), and the still picture the glide hands back is Home's own.
    #[test]
    fn a_tile_taken_while_another_goes_into_the_bin_lets_the_others_close_up_on_the_curve() {
        let _look = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
        let mut sim = sim();
        let installed = sim.s.apps.clone();
        sim.enter();
        // tile 1 carried and let go over the bin (main.rs): it is gone, its pixels the bin's
        let mid = |sim: &Sim, i: usize| { let r = sim.home.tile_rect(i).unwrap(); ((r.x0 + r.x1) / 2, (r.y0 + r.y1) / 2) };
        let (x, y) = mid(&sim, 1);
        sim.down(x, y);
        sim.moved(x + 14, y);
        sim.frame();
        let cr = sim.carry.take().unwrap();
        let id = cr.name.clone();
        sim.home.lifted = None;
        sim.home.apart.retain(|n| *n != id);
        sim.home.gone = Some(id.clone());
        let mut swallow = Some(glide::Swallow { id: id.clone(), sprite: cr.into_canvases().0, from: (x as f32, y as f32), closed: false });
        for _ in 0..3 {
            sim.frame();
        }
        // another taken hold of before the gap closes
        let held = sim.s.apps[4].name.clone();
        let now = sim.clock();
        let (home, s, tiles) = (&mut sim.home, &mut sim.s, sim.tiles);
        let i = crate::bin_before_pick(home, s, &installed, 0, &mut swallow, &mut sim.gliding, &mut sim.flat, &mut sim.was_flat, &mut sim.stage, &sim.fonts, tiles, Some(held.clone()), now);
        assert!(swallow.is_none() && sim.home.gone.is_none());
        assert!(!sim.s.apps.iter().any(|a| a.name == id), "taken off Home");
        assert_eq!(i.map(|i| sim.s.apps[i].name.clone()), Some(held));
        assert!(sim.gliding.is_some(), "the others close up on the curve");
        let mut frames = 0;
        while sim.gliding.is_some() {
            sim.frame();
            frames += 1;
            assert!(frames < 60);
        }
        assert!(frames > 20, "{frames}");
        let anew = sim.still_anew();
        let (wrong, first) = unlike(&sim.flat.as_ref().unwrap().canvas, &anew, sim.tiles);
        assert_eq!(wrong, 0, "the still picture after the gap closed: {first:?}");
        assert_eq!(sim.drawn_anew, 0, "Home was drawn whole");
    }

    /// A tile picked up while the others glide is taken with the pixels the glide has for it
    /// (it was drawn on its own), and once all is at rest the still picture is Home's own.
    #[test]
    fn a_tile_picked_up_while_the_others_glide_is_taken_from_the_glide() {
        let _look = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
        let mut sim = sim();
        sim.enter();
        let mid = |sim: &Sim, i: usize| { let r = sim.home.tile_rect(i).unwrap(); ((r.x0 + r.x1) / 2, (r.y0 + r.y1) / 2) };
        let (x, y) = mid(&sim, 1);
        sim.down(x, y);
        sim.moved(x + 14, y);
        sim.frame();
        // over tile 4: the two change places and the others glide
        let to = mid(&sim, 4);
        for k in 1..=12 {
            let p = (x + 14 + (to.0 - x - 14) * k / 12, y + (to.1 - y) * k / 12);
            sim.moved(p.0, p.1);
            sim.frame();
        }
        assert!(sim.gliding.is_some(), "an exchange");
        sim.up(to.0, to.1);
        sim.frame();
        // another taken hold of while they glide
        let k = (0..sim.s.apps.len()).find(|&k| {
            let n = &sim.s.apps[k].name;
            sim.carry.as_ref().is_none_or(|c| c.name != *n) && sim.gliding.as_ref().unwrap().sprite_at(n).is_some() && sim.home.tile_rect(k).unwrap().y1 < H as i32
        }).expect("a gliding tile");
        let name = sim.s.apps[k].name.clone();
        let theirs = sim.gliding.as_ref().unwrap().sprite_at(&name).unwrap();
        let (x, y) = mid(&sim, k);
        sim.down(x, y);
        sim.moved(x + 14, y);
        assert_eq!(sim.carry.as_ref().map(|c| (c.name.clone(), c.sprite_at())), Some((name, theirs)), "its pixels are the glide's");
        sim.frame();
        sim.up(x + 14, y);
        for _ in 0..90 {
            sim.frame();
        }
        assert!(sim.gliding.is_none() && sim.carry.is_none());
        let anew = sim.still_anew();
        let (wrong, first) = unlike(&sim.flat.as_ref().unwrap().canvas, &anew, sim.tiles);
        assert_eq!(wrong, 0, "the still picture once all is at rest: {first:?}");
        assert_eq!(sim.drawn_anew, 0);
    }

    /// A tile cut off by the foot of the glass is picked up from edit mode's still picture as
    /// any other (it was drawn on its own and the whole of Home drawn anew on the next frame:
    /// 53 to 85 ms on the phone), its place there left as ground, and let go it is put back.
    #[test]
    fn a_tile_cut_off_at_the_foot_is_taken_without_drawing_home_whole() {
        let _look = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
        let mut s = crate::preview::state(0);
        s.apps = apps();
        s.running.clear();
        let mut sim = Sim::new(s, false);
        sim.frozen = true;
        sim.frame();
        let foot = H as i32;
        let i = (0..sim.s.apps.len()).find(|&i| sim.home.tile_rect(i).is_some_and(|r| r.y0 < foot - 60 && r.y1 > foot)).expect("a tile cut off at the foot");
        let (cell, name) = (sim.home.tile_rect(i).unwrap(), sim.s.apps[i].name.clone());
        let at = ((cell.x0 + cell.x1) / 2, foot - 40);
        sim.down(at.0, at.1);
        // (moved past the slop, sideways: it stays over its own place)
        sim.moved(at.0 + 14, at.1);
        let drawn = sim.drawn_anew;
        let (kind, _) = sim.frame();
        assert_eq!(kind, "picked up");
        assert_eq!(sim.drawn_anew, drawn, "Home was drawn whole for it");
        assert!(sim.carry.as_ref().is_some_and(|c| c.name == name));
        let still = sim.flat.as_ref().expect("the still picture is kept");
        let ground = violet::faceplate::g().chassis;
        let mid = ((cell.x0 + cell.x1) / 2, (cell.y0 + foot) / 2);
        assert_eq!(still.canvas.get(mid.0, mid.1), ground, "its place in the still picture is ground");
        let anew = sim.still_anew();
        let (wrong, first) = unlike(&sim.flat.as_ref().unwrap().canvas, &anew, sim.tiles);
        assert_eq!(wrong, 0, "the still picture is Home's own without it: {first:?}");
        for _ in 0..3 {
            sim.frame();
        }
        sim.up(at.0 + 14, at.1);
        let mut kinds = Vec::new();
        for _ in 0..60 {
            kinds.push(sim.frame().0);
        }
        assert!(kinds.contains(&"put back in the still picture"), "{kinds:?}");
        assert_eq!(sim.drawn_anew, drawn, "Home was drawn whole for it: {kinds:?}");
        let anew = sim.still_anew();
        let (wrong, first) = unlike(&sim.flat.as_ref().unwrap().canvas, &anew, sim.tiles);
        assert_eq!(wrong, 0, "put back, the still picture is Home's own: {first:?}");
        assert_ne!(sim.flat.as_ref().unwrap().canvas.get(mid.0, mid.1), ground);
    }

    /// Home scrolled, the tile at the top (partly under the glass, above the tiles' part) is
    /// carried down and the others close up without Home scrolling: at Done the rows under the
    /// glass show the tiles where they now stand, as Home draws them whole (edit mode's frames
    /// lay only the tiles' part; Done used to draw Home whole).
    #[test]
    fn done_after_the_tiles_under_the_glass_changed_places_shows_them_where_they_stand() {
        let _look = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
        let mut sim = sim();
        sim.home.scroll = 37.0;
        sim.enter();
        let tiles = sim.tiles;
        let mid = |sim: &Sim, i: usize| { let r = sim.home.tile_rect(i).unwrap(); ((r.x0 + r.x1) / 2, (r.y0 + r.y1) / 2) };
        let top = sim.home.tile_rect(0).unwrap();
        assert!(top.y0 < tiles.y0, "the first tile is partly under the glass");
        let order: Vec<String> = sim.s.apps.iter().map(|a| a.name.clone()).collect();
        let (x, y) = mid(&sim, 0);
        sim.down(x, y);
        sim.moved(x, y + 14);
        sim.frame();
        // (to the middle of a tile further down, away from the edges where Home would scroll)
        let k = (1..sim.s.apps.len()).find(|&k| { let (_, ty) = mid(&sim, k); ty > y + 200 && carry::scroll_depth(ty) == 0.0 }).expect("a tile further down");
        let to = mid(&sim, k);
        for n in 1..=12 {
            sim.moved(x + (to.0 - x) * n / 12, y + 14 + (to.1 - y - 14) * n / 12);
            sim.frame();
        }
        sim.up(to.0, to.1);
        for _ in 0..90 {
            sim.frame();
        }
        assert_eq!(sim.home.scroll, 37.0, "Home did not scroll");
        assert_ne!(sim.s.apps.iter().map(|a| a.name.clone()).collect::<Vec<_>>(), order, "the tiles changed places");
        assert!(sim.gliding.is_none() && sim.carry.is_none() && sim.settling.is_empty());
        let (made, _) = sim.done();
        assert!(made, "Home was drawn whole at Done");
        crate::unblur(&mut sim.cv);
        let rest = whole(&mut sim, false);
        // the rows under the glass: where the tiles stand now
        let band = Rect::new(0, 0, W as i32, tiles.y0);
        assert_eq!(first_unlike(&sim.cv, &rest, band), None, "the rows under the glass after Done");
        // and all of it (Home scrolled by whole logical pixels: a tile drawn on its own for the
        // glide prints its name as Home does; by half ones it is a half pixel off, as Home's own
        // scrolling leaves it)
        let (wrong, first) = unlike(&sim.cv, &rest, sim.cv.bounds());
        assert_eq!(wrong, 0, "the screen after Done, the first unlike at {first:?}");
    }
}

