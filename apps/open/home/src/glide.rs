//! Edit mode's one movement (Round 24, os/shell.js › glide; interactions.resize): when a tile
//! is given another size, or one goes into the bin, every tile goes from where it was to where
//! it now stands on one curve, x(t) = 1 − e^(−t / 0.085 s) cut off at 0.6 s. A tile whose
//! size changes is not stretched: its box goes from its old width and height to the new ones,
//! its inside laid out for that box each frame, its name and picture in their corners; it lies
//! over the others and holds still. The others go on trembling while they glide.
//!
//! What it costs (Home is drawn by the processor): a tile that only moves is drawn once, at
//! the start, or taken from edit mode's still picture where it stood in it; each frame its
//! pixels are set at its place of the moment and the tremble turns them (tremble.rs), as it
//! does every frame of edit mode. Only a tile that changes its size is drawn anew each frame.
use std::collections::HashMap;
use std::time::Instant;

use crate::bento::Home;
use crate::ui::State;
use violet::{Canvas, Rect};

/// Edit mode's still picture (Home drawn once without the tremble) and where each tile stands
/// in it, by name: the tiles of a glide are taken from it.
pub struct Still {
    pub canvas: Canvas,
    pub rects: HashMap<String, Rect>,
}

/// The canvases a glide draws into, kept from one glide to the next (two of the screen's
/// size: allocating them at the start of a glide would cost its first frame); and the tiles'
/// canvases of glides that are over, for the next one's tiles (a tile's canvas new at every
/// exchange, the whole screen's worth of them, cost the frame of the exchange on the phone:
/// fresh memory is found page by page as it is first written).
#[derive(Default)]
pub struct Stage {
    base: Option<Canvas>,
    flat: Option<Canvas>,
    spare: Vec<Canvas>,
    /// the base is the ground alone over this area, in this tone (laid again only if not)
    plain: Option<(Rect, u32)>,
}

/// The most kept for the next glide: tiles' canvases worth two screens.
const SPARE: usize = 2 * violet::W * violet::H;

impl Stage {
    /// A canvas of `w` × `h` for a tile: one kept, or a new one (what it holds is not cleared).
    pub fn canvas(&mut self, w: usize, h: usize) -> Canvas {
        match self.spare.iter().rposition(|c| (c.w, c.h) == (w, h)) {
            Some(k) => self.spare.swap_remove(k),
            None => Canvas::new(w, h),
        }
    }

    /// A tile's canvas no longer needed: kept for the next.
    pub fn keep(&mut self, mut c: Canvas) {
        if self.spare.iter().map(|c| c.w * c.h).sum::<usize>() + c.w * c.h <= SPARE {
            c.reset_clip();
            self.spare.push(c);
        }
    }
}

pub struct Glide {
    began: Instant,
    /// where each tile was (on the glass, device pixels), by name
    from: HashMap<String, Rect>,
    /// tiles whose size changes, drawn anew every frame over the others
    sized: Vec<String>,
    /// tiles that only move: their pixels
    sprites: HashMap<String, Canvas>,
    /// the tile whose key was touched: its key starts `pulse` times its size
    pulse: Option<String>,
    /// frames, and the time spent drawing them
    pub frames: u32,
    pub drawing: std::time::Duration,
    pub longest: std::time::Duration,
}

/// `a` on its way to `b`, `k` of the way: its top left corner and its width and height.
pub fn between(a: Rect, b: Rect, k: f32) -> Rect {
    let at = |p: i32, q: i32| (p as f32 + (q - p) as f32 * k).round() as i32;
    let (x0, y0) = (at(a.x0, b.x0), at(a.y0, b.y0));
    Rect::new(x0, y0, x0 + at(a.width(), b.width()), y0 + at(a.height(), b.height()))
}

/// Copy `sprite` with its top left at (`x`, `y`) into `out`, within `area`.
pub fn blit(out: &mut Canvas, sprite: &Canvas, x: i32, y: i32, area: Rect) {
    let dst = Rect::new(x, y, x + sprite.w as i32, y + sprite.h as i32).intersect(area);
    if dst.is_empty() {
        return;
    }
    let (sx0, len) = ((dst.x0 - x) as usize, (dst.x1 - dst.x0) as usize);
    for yy in dst.y0..dst.y1 {
        let s = (yy - y) as usize * sprite.w + sx0;
        let d = yy as usize * out.w + dst.x0 as usize;
        out.px[d..d + len].copy_from_slice(&sprite.px[s..s + len]);
    }
}

/// A tile drawn on its own, its box filling a canvas of its size.
pub fn draw_alone(home: &Home, s: &State, i: usize, w: i32, h: i32) -> Option<Canvas> {
    draw_alone_in(home, s, i, Canvas::new(w.max(1) as usize, h.max(1) as usize))
}

/// A tile drawn on its own into `sprite` (a canvas of its size, whatever it held).
pub fn draw_alone_in(home: &Home, s: &State, i: usize, mut sprite: Canvas) -> Option<Canvas> {
    let cell = home.cell(i)?;
    sprite.reset_clip();
    let all = sprite.bounds();
    sprite.fill(all, violet::faceplate::g().chassis);
    home.draw_tile(&mut sprite, s, i, all, cell, all, 1.0);
    Some(sprite)
}

/// The pixels of `r` in `from` (wholly inside it) into a canvas of `stage`'s.
pub fn cut(stage: &mut Stage, from: &Canvas, r: Rect) -> Canvas {
    let (w, h) = (r.width() as usize, r.height() as usize);
    let mut c = stage.canvas(w, h);
    for y in 0..h {
        let at = (r.y0 as usize + y) * from.w + r.x0 as usize;
        c.px[y * w..(y + 1) * w].copy_from_slice(&from.px[at..at + w]);
    }
    c
}

impl Glide {
    /// The tiles have just taken their new places (`home.cells`); `from` is where each stood
    /// on the glass a moment ago. `still`: edit mode's still picture of that moment, if there
    /// is one; `before`: a glide that is still under way (its tiles are taken over); `now`:
    /// when it begins.
    #[allow(clippy::too_many_arguments)]
    pub fn start(home: &Home, s: &State, fonts: &violet::Fonts, stage: &mut Stage, area: Rect, from: HashMap<String, Rect>, pulse: Option<String>, still: Option<Still>, before: Option<Glide>, now: Instant) -> Glide {
        let mut before = before.map(|g| g.sprites).unwrap_or_default();
        let mut sprites = HashMap::new();
        let mut sized = Vec::new();
        for (i, app) in s.apps.iter().enumerate() {
            // (a tile carried, or coming down where it belongs, is drawn apart over the glide:
            // os/shell.js glide() leaves `.os-lift` out)
            if home.gone.as_deref() == Some(app.name.as_str()) || home.is_apart(&app.name) {
                continue;
            }
            let Some(to) = home.tile_rect(i) else { continue };
            let was = from.get(&app.name).copied().unwrap_or(to);
            if (was.width(), was.height()) != (to.width(), to.height()) {
                sized.push(app.name.clone());
                continue;
            }
            // a tile that is below the glass, or above it, all the way is not seen
            if (was.y0 >= area.y1 && to.y0 >= area.y1) || (was.y1 <= area.y0 && to.y1 <= area.y0) {
                continue;
            }
            let (w, h) = (to.width(), to.height());
            let sprite = match before.remove(&app.name).filter(|c| (c.w as i32, c.h as i32) == (w, h)) {
                Some(c) => Some(c),
                None => match still.as_ref().filter(|st| st.rects.get(&app.name) == Some(&was) && area.intersect(was) == was) {
                    Some(st) => Some(cut(stage, &st.canvas, was)),
                    None => {
                        let c = stage.canvas(w.max(1) as usize, h.max(1) as usize);
                        draw_alone_in(home, s, i, c)
                    }
                },
            };
            if let Some(c) = sprite {
                sprites.insert(app.name.clone(), c);
            }
        }
        // (the last glide's tiles not taken over: their canvases for the next)
        for (_, c) in before.drain() {
            stage.keep(c);
        }
        // the one the finger changed lies over every other
        if let Some(p) = pulse.as_ref() {
            if let Some(k) = sized.iter().position(|n| n == p) {
                let n = sized.remove(k);
                sized.push(n);
            }
        }
        // the ground the tiles move over, and the field when it is always there
        let (w, h) = (violet::W, violet::H);
        let base = stage.base.get_or_insert_with(|| Canvas::new(w, h));
        let ground = violet::faceplate::g().chassis;
        let field = crate::bento::field().union(crate::bento::mic()).offset(0, -violet::faceplate::px(home.scroll)).intersect(area);
        let plain = !(crate::bento::bar_always() && !home.searching && !field.is_empty());
        // (the ground alone, as it was laid for the last glide: as it stands)
        if !(plain && stage.plain == Some((area, ground))) {
            base.set_clip(area);
            base.fill(area, ground);
            if !plain {
                home.draw(base, fonts, s, field);
            }
            base.reset_clip();
            stage.plain = plain.then_some((area, ground));
        }
        // (the still picture's canvas is drawn into from here on: it is not allocated anew)
        if stage.flat.is_none() {
            stage.flat = Some(still.map(|st| st.canvas).filter(|c| (c.w, c.h) == (w, h)).unwrap_or_else(|| Canvas::new(w, h)));
        }
        Glide { began: now, from, sized, sprites, pulse, frames: 0, drawing: Default::default(), longest: Default::default() }
    }

    /// A tile drawn apart until now (carry.rs) has come down in its place: from here on it is
    /// the glide's, where it stands, with its pixels.
    pub fn adopt(&mut self, name: &str, sprite: Canvas) {
        self.from.remove(name);
        self.sized.retain(|n| n != name);
        self.sprites.insert(name.to_string(), sprite);
    }

    /// Home scrolled by `dy` device px while the glide goes on (a carried tile at the edge):
    /// where the tiles set off from moves with it. A tile that was out of sight all the way
    /// when the glide began had no pixels taken: one that comes into view now is drawn on its
    /// own (it was missing from every frame, and from the still picture the glide hands back
    /// at its end, so it stayed missing). The ground under the tiles is laid again for where
    /// Home now stands (the field, when it is always there, scrolls with the tiles).
    #[allow(clippy::too_many_arguments)]
    pub fn shift(&mut self, dy: i32, home: &Home, s: &State, fonts: &violet::Fonts, stage: &mut Stage, area: Rect, now: Instant) {
        if dy == 0 {
            return;
        }
        for r in self.from.values_mut() {
            *r = r.offset(0, dy);
        }
        let k = self.progress(now);
        for (i, app) in s.apps.iter().enumerate() {
            if home.gone.as_deref() == Some(app.name.as_str()) || home.is_apart(&app.name) {
                continue;
            }
            if self.sprites.contains_key(&app.name) || self.sized.contains(&app.name) {
                continue;
            }
            let Some(to) = home.tile_rect(i) else { continue };
            let r = self.from.get(&app.name).map_or(to, |was| between(*was, to, k));
            // (in sight now, or on its way into sight before the glide ends)
            if !r.touches(area) && !to.touches(area) {
                continue;
            }
            let c = stage.canvas(to.width().max(1) as usize, to.height().max(1) as usize);
            if let Some(c) = draw_alone_in(home, s, i, c) {
                self.sprites.insert(app.name.clone(), c);
            }
        }
        if crate::bento::bar_always() && !home.searching {
            stage.plain = None;
            if let Some(base) = stage.base.as_mut() {
                base.set_clip(area);
                base.fill(area, violet::faceplate::g().chassis);
                let field = crate::bento::field().union(crate::bento::mic()).offset(0, -violet::faceplate::px(home.scroll)).intersect(area);
                if !field.is_empty() {
                    home.draw(base, fonts, s, field);
                }
                base.reset_clip();
            }
        }
    }

    /// How far along the curve it is.
    pub fn progress(&self, now: Instant) -> f32 {
        crate::foot::expo(now.saturating_duration_since(self.began).as_secs_f32())
    }

    pub fn done(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.began).as_secs_f32() >= violet::faceplate::interactions::resize::DURATION
    }

    /// Where every tile is at `now`, by name (a glide begun now starts from here).
    pub fn rects(&self, home: &Home, s: &State, now: Instant) -> HashMap<String, Rect> {
        let k = self.progress(now);
        let mut out = home.rects(&s.apps);
        for (name, r) in out.iter_mut() {
            if let Some(was) = self.from.get(name) {
                *r = between(*was, *r, k);
            }
        }
        out
    }

    /// One frame into `out` within `area` (the tiles' part of the glass): the tiles at their
    /// places of the moment, trembling (`phases`: each tile's place in the tremble), and the
    /// tiles that change their size over them. When the glide is over, its last frame (the
    /// tiles where they now stand, still) is handed back as edit mode's still picture.
    #[allow(clippy::too_many_arguments)]
    pub fn frame(&mut self, out: &mut Canvas, stage: &mut Stage, home: &Home, s: &State, area: Rect, phases: &[usize], t_ms: f64, now: Instant) -> Option<Still> {
        let drawing = Instant::now();
        let k = self.progress(now);
        let last = self.done(now);
        let (Some(base), Some(flat)) = (stage.base.as_ref(), stage.flat.as_mut()) else { return None };
        // the ground, but where a tile's pixels are set below (the whole of each)
        let mut covered = Vec::with_capacity(self.sprites.len());
        for (i, app) in s.apps.iter().enumerate() {
            if home.gone.as_deref() == Some(app.name.as_str()) || home.is_apart(&app.name) || self.sized.contains(&app.name) {
                continue;
            }
            if let (Some(sprite), Some(to)) = (self.sprites.get(&app.name), home.tile_rect(i)) {
                let r = self.from.get(&app.name).map_or(to, |was| between(*was, to, k));
                covered.push(Rect::new(r.x0, r.y0, r.x0 + sprite.w as i32, r.y0 + sprite.h as i32).intersect(area));
            }
        }
        crate::tremble::copy_around(flat, base, area, &covered);
        let mut turned = vec![Rect::new(0, 0, 0, 0); phases.iter().map(|p| p + 1).max().unwrap_or(0)];
        let mut over = Vec::new();
        let mut rects = HashMap::new();
        for (i, app) in s.apps.iter().enumerate() {
            if home.gone.as_deref() == Some(app.name.as_str()) || home.is_apart(&app.name) {
                continue;
            }
            let Some(to) = home.tile_rect(i) else { continue };
            let r = self.from.get(&app.name).map_or(to, |was| between(*was, to, k));
            // (where each stands, for the still picture the last frame hands back)
            if last {
                rects.insert(app.name.clone(), r);
            }
            if let Some(at) = self.sized.iter().position(|n| *n == app.name) {
                over.push((at, i, r));
            } else if let Some(sprite) = self.sprites.get(&app.name) {
                blit(flat, sprite, r.x0, r.y0, area);
                if let Some(&p) = phases.get(i) {
                    turned[p] = r;
                }
            }
        }
        if last {
            // the still picture of edit mode from here on: every tile in its place
            over.sort_by_key(|o| o.0);
            for &(_, i, r) in &over {
                if let Some(cell) = home.cell(i) {
                    home.draw_tile(flat, s, i, r, cell, area, 1.0);
                    if let Some(&p) = phases.get(i) {
                        turned[p] = r;
                    }
                }
            }
            flat.reset_clip();
            crate::tremble::compose(out, flat, &turned, area, t_ms, violet::faceplate::g().chassis);
        } else {
            crate::tremble::compose(out, flat, &turned, area, t_ms, violet::faceplate::g().chassis);
            over.sort_by_key(|o| o.0);
            let pulse = violet::faceplate::interactions::resize::PULSE;
            for &(_, i, r) in &over {
                if let Some(cell) = home.cell(i) {
                    let key = if self.pulse.as_deref() == Some(s.apps[i].name.as_str()) { pulse + (1.0 - pulse) * k } else { 1.0 };
                    home.draw_tile(out, s, i, r, cell, area, key);
                }
            }
            out.reset_clip();
        }
        let took = drawing.elapsed();
        self.frames += 1;
        self.drawing += took;
        self.longest = self.longest.max(took);
        if last {
            for (_, c) in self.sprites.drain() {
                stage.keep(c);
            }
            let canvas = stage.flat.take()?;
            return Some(Still { canvas, rects });
        }
        None
    }
}

/// The size a tile goes into the bin from: the size it was carried at (os.css `.os-lift`).
pub const SWALLOW_FROM: f32 = crate::carry::LIFT;

/// A tile going into the bin (os/shell.js › carry › onEnd): from where it was let go it goes
/// small toward the middle of the key and is gone in `swallow` seconds.
pub struct Swallow {
    pub id: String,
    pub sprite: Canvas,
    /// its middle when it was let go (device pixels)
    pub from: (f32, f32),
    /// the glide that closes the gap has begun
    pub closed: bool,
}

impl Swallow {
    /// Draw it at `t` seconds after it was let go, within `area`; false once it is gone.
    pub fn draw(&self, out: &mut Canvas, t: f32, area: Rect) -> bool {
        let span = violet::faceplate::interactions::edit_foot::SWALLOW;
        if t >= span {
            return false;
        }
        let k = crate::foot::swallow(t / span);
        let (kx, ky) = Home::foot_middle();
        let (cx, cy) = (self.from.0 + (kx - self.from.0) * k, self.from.1 + (ky - self.from.1) * k);
        // (the reference's keyframes: from its lifted size, 1.04, to 0.12 of it, from seen to
        // gone)
        let scale = SWALLOW_FROM + (0.12 - SWALLOW_FROM) * k;
        let alpha = ((1.0 - k) * 256.0) as u32;
        let (w, h) = (self.sprite.w as f32 * scale, self.sprite.h as f32 * scale);
        let dst = Rect::new((cx - w / 2.0).round() as i32, (cy - h / 2.0).round() as i32, (cx + w / 2.0).round() as i32, (cy + h / 2.0).round() as i32).intersect(area);
        if dst.is_empty() || alpha == 0 {
            return true;
        }
        let ground = violet::faceplate::g().chassis;
        let (x0, y0) = (cx - w / 2.0, cy - h / 2.0);
        for y in dst.y0..dst.y1 {
            let sy = (((y as f32 + 0.5 - y0) / scale) as usize).min(self.sprite.h - 1);
            for x in dst.x0..dst.x1 {
                let sx = (((x as f32 + 0.5 - x0) / scale) as usize).min(self.sprite.w - 1);
                let p = self.sprite.px[sy * self.sprite.w + sx];
                // (the ground in the tile's corners is not part of it)
                if p == ground {
                    continue;
                }
                let at = y as usize * out.w + x as usize;
                out.px[at] = violet::canvas::mix_w(out.px[at], p, alpha);
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_on_its_way_keeps_its_top_left_and_changes_its_real_size() {
        let _look = violet::faceplate::look::hold_worn();
        let a = Rect::new(48, 760, 710, 1080);
        let b = Rect::new(48, 760, 710, 1420);
        for k in [0.0, 0.3, 0.63, 1.0] {
            let r = between(a, b, k);
            assert_eq!((r.x0, r.y0), (48, 760), "its top and left edges do not move");
            assert_eq!(r.width(), 662);
        }
        assert_eq!(between(a, b, 0.5).height(), 490);
        assert_eq!(between(a, b, 1.0), b);
    }

    /// The tiles' canvases of a glide that is over are the next glide's: an exchange takes no
    /// fresh memory for its tiles (found page by page on the phone as it is first written).
    #[test]
    fn a_glide_takes_its_tiles_canvases_from_the_last_one() {
        let _look = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::settings_from(&[]));
        let s = crate::pull::tests::state();
        let mut home = Home::new();
        home.editing = true;
        home.arrange(&s.apps);
        let fonts = violet::Fonts::faceplate();
        let area = Rect::new(0, violet::faceplate::px(crate::bento::FIELD_Y), violet::W as i32, violet::H as i32);
        let mut stage = Stage::default();
        let t0 = Instant::now();
        let mut out = Canvas::new(violet::W, violet::H);
        let mut g = Glide::start(&home, &s, &fonts, &mut stage, area, home.rects(&s.apps), None, None, None, t0);
        let n = g.sprites.len();
        assert!(n > 2, "{n}");
        let theirs: Vec<*const u32> = g.sprites.values().map(|c| c.px[..].as_ptr()).collect();
        let still = g.frame(&mut out, &mut stage, &home, &s, area, &[], 0.0, t0 + std::time::Duration::from_secs(2)).expect("over");
        assert_eq!(stage.spare.len(), n, "its tiles' canvases are kept");
        // the next glide, from the still picture: every tile's canvas is one of those
        let g = Glide::start(&home, &s, &fonts, &mut stage, area, still.rects.clone(), None, Some(still), None, t0);
        assert!(g.sprites.values().all(|c| theirs.contains(&c.px[..].as_ptr())), "a tile's canvas was new");
        assert!(stage.spare.is_empty());
        // a size kept is given again; another is new
        let c = Canvas::new(30, 20);
        let p = c.px[..].as_ptr();
        stage.keep(c);
        assert_eq!(stage.canvas(30, 20).px[..].as_ptr(), p);
        stage.keep(Canvas::new(30, 20));
        assert_eq!((stage.canvas(31, 20).w, stage.spare.len()), (31, 1));
    }

    /// Home scrolls under a carried tile while the others glide (home-20 with home-3): a tile
    /// that was below the glass when the glide began, and so had no pixels taken, is drawn
    /// when it comes into view, and it is in the still picture the glide hands back.
    #[test]
    fn a_tile_that_comes_into_view_under_a_glide_is_there() {
        let _look = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::settings_from(&[]));
        let mut s = crate::pull::tests::state();
        // (enough tiles to go past the foot of the glass)
        let more: Vec<crate::ui::App> = (0..4).flat_map(|k| s.apps.iter().map(move |a| crate::ui::App { name: format!("{}{k}", a.name), title: a.title.clone() })).collect();
        s.apps.extend(more);
        let mut home = Home::new();
        home.editing = true;
        home.arrange(&s.apps);
        let fonts = violet::Fonts::faceplate();
        let area = Rect::new(0, violet::faceplate::px(crate::bento::FIELD_Y), violet::W as i32, violet::H as i32);
        let Some(hidden) = (0..s.apps.len()).rev().find(|&i| home.tile_rect(i).unwrap().y0 >= area.y1) else {
            panic!("a tile below the glass: max scroll {}", home.max_scroll());
        };
        let name = s.apps[hidden].name.clone();
        let mut stage = Stage::default();
        let mut g = Glide::start(&home, &s, &fonts, &mut stage, area, home.rects(&s.apps), None, None, None, Instant::now());
        assert!(!g.sprites.contains_key(&name));
        let was = violet::faceplate::px(home.scroll);
        home.scroll = home.max_scroll();
        let shift = violet::faceplate::px(home.scroll) - was;
        let to = home.tile_rect(hidden).unwrap();
        assert!(to.touches(area), "{to:?}");
        g.shift(-shift, &home, &s, &fonts, &mut stage, area, Instant::now());
        assert!(g.sprites.contains_key(&name));
        let mut out = Canvas::new(violet::W, violet::H);
        let still = g.frame(&mut out, &mut stage, &home, &s, area, &[], 0.0, Instant::now() + std::time::Duration::from_secs(2)).expect("over");
        let (cx, cy) = ((to.x0 + to.x1) / 2, ((to.y0 + to.y1) / 2).min(area.y1 - 1));
        assert_ne!(still.canvas.get(cx, cy), violet::faceplate::g().chassis, "the tile is in the still picture");
    }
}
