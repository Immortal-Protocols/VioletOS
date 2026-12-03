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
/// size: allocating them at the start of a glide would cost its first frame).
#[derive(Default)]
pub struct Stage {
    base: Option<Canvas>,
    flat: Option<Canvas>,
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
fn blit(out: &mut Canvas, sprite: &Canvas, x: i32, y: i32, area: Rect) {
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
    let cell = home.cell(i)?;
    let mut sprite = Canvas::new(w.max(1) as usize, h.max(1) as usize);
    let all = sprite.bounds();
    sprite.fill(all, violet::faceplate::g().chassis);
    home.draw_tile(&mut sprite, s, i, all, cell, all, 1.0);
    Some(sprite)
}

impl Glide {
    /// The tiles have just taken their new places (`home.cells`); `from` is where each stood
    /// on the glass a moment ago. `still`: edit mode's still picture of that moment, if there
    /// is one; `before`: a glide that is still under way (its tiles are taken over).
    #[allow(clippy::too_many_arguments)]
    pub fn start(home: &Home, s: &State, fonts: &violet::Fonts, stage: &mut Stage, area: Rect, from: HashMap<String, Rect>, pulse: Option<String>, still: Option<Still>, before: Option<Glide>) -> Glide {
        let mut before = before.map(|g| g.sprites).unwrap_or_default();
        let mut sprites = HashMap::new();
        let mut sized = Vec::new();
        for (i, app) in s.apps.iter().enumerate() {
            if home.gone.as_deref() == Some(app.name.as_str()) {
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
                    Some(st) => {
                        let mut c = Canvas::new(w as usize, h as usize);
                        for y in 0..h as usize {
                            let at = (was.y0 as usize + y) * st.canvas.w + was.x0 as usize;
                            c.px[y * w as usize..(y + 1) * w as usize].copy_from_slice(&st.canvas.px[at..at + w as usize]);
                        }
                        Some(c)
                    }
                    None => draw_alone(home, s, i, w, h),
                },
            };
            if let Some(c) = sprite {
                sprites.insert(app.name.clone(), c);
            }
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
        base.set_clip(area);
        base.fill(area, violet::faceplate::g().chassis);
        if crate::bento::bar_always() && !home.searching {
            let field = crate::bento::field().union(crate::bento::mic()).offset(0, -violet::faceplate::px(home.scroll)).intersect(area);
            if !field.is_empty() {
                home.draw(base, fonts, s, field);
            }
        }
        base.reset_clip();
        // (the still picture's canvas is drawn into from here on: it is not allocated anew)
        if stage.flat.is_none() {
            stage.flat = Some(still.map(|st| st.canvas).filter(|c| (c.w, c.h) == (w, h)).unwrap_or_else(|| Canvas::new(w, h)));
        }
        Glide { began: Instant::now(), from, sized, sprites, pulse, frames: 0, drawing: Default::default(), longest: Default::default() }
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
        for y in area.y0..area.y1 {
            let row = y as usize * flat.w;
            flat.px[row + area.x0 as usize..row + area.x1 as usize].copy_from_slice(&base.px[row + area.x0 as usize..row + area.x1 as usize]);
        }
        let mut turned = vec![Rect::new(0, 0, 0, 0); phases.iter().map(|p| p + 1).max().unwrap_or(0)];
        let mut over = Vec::new();
        let mut rects = HashMap::new();
        for (i, app) in s.apps.iter().enumerate() {
            if home.gone.as_deref() == Some(app.name.as_str()) {
                continue;
            }
            let Some(to) = home.tile_rect(i) else { continue };
            let r = self.from.get(&app.name).map_or(to, |was| between(*was, to, k));
            rects.insert(app.name.clone(), r);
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
            let canvas = stage.flat.take()?;
            return Some(Still { canvas, rects });
        }
        None
    }
}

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
        // (the reference's keyframes: from its size to 0.12 of it, from seen to gone)
        let scale = 1.0 + (0.12 - 1.0) * k;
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
}
