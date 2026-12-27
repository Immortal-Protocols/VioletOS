//! A tile pressed (the reference's `pressable`, src/motion/gesture.js; fp-app): the whole tile,
//! its box, its name and its picture, goes down to `pressScale(side)` of its size on the press
//! spring (0.16 s, damping 0.9) and comes back on it when the finger lifts or leaves it, from
//! where it is with the speed it has. Its tones change at once, as `[data-pressed]` does.
//!
//! What it costs: the tile is drawn once on its own in its pressed tones (and once more in its
//! own when it is let go); each frame its pixels are set at its size of the moment about its
//! middle within its own box (land.rs `scaled`), nothing else of Home is drawn.
use std::time::Instant;

use crate::bento::Home;
use crate::ui::State;
use violet::faceplate::{self as fp, spring::Motion, tokens};
use violet::{Canvas, Rect};

/// Its size rests within this of where it is going.
const REST: f32 = 0.0005;

/// The size a pressed tile whose box is `r` goes down to (`pressScale` of its shorter side: two
/// logical px off each edge, between 0.9 and 0.99).
pub fn rest(r: Rect) -> f32 {
    tokens::press_scale(r.width().min(r.height()) as f32 / fp::SCALE)
}

pub struct Press {
    pub name: String,
    pub rect: Rect,
    sprite: Canvas,
    scale: Motion,
    /// the finger is still on it
    pub down: bool,
    /// the last frame drawn
    pub drawn: Instant,
}

impl Press {
    /// The tile `i` was pressed (`s.pressed` is it): it goes down from `from`, its size now, at
    /// `speed` (a part of its size a second: a tile still taking its landing hands over the
    /// way it is going). Takes its tile canvas from `stage` instead of allocating fresh memory.
    pub fn start_in(home: &Home, s: &State, i: usize, from: f32, speed: f32, stage: &mut crate::glide::Stage) -> Option<Press> {
        let rect = home.tile_rect(i)?;
        let (w, h) = (rect.width().max(1) as usize, rect.height().max(1) as usize);
        let mut sprite = stage.canvas(w, h);
        if !draw_sprite_in(home, s, i, &mut sprite, s.pressed == Some(i)) {
            stage.keep(sprite);
            return None;
        }
        let mut scale = Motion::at(from);
        scale.to(rest(rect), speed);
        Some(Press { name: s.apps[i].name.clone(), rect, sprite, scale, down: true, drawn: Instant::now() })
    }

    /// The finger lifted or left it: its own tones again at once (reusing the existing canvas
    /// in place), and back to its size from where it is, keeping its speed.
    pub fn release(&mut self, home: &Home, s: &State) {
        self.down = false;
        if let Some(i) = s.apps.iter().position(|a| a.name == self.name) {
            let _ = draw_sprite_in(home, s, i, &mut self.sprite, false);
        }
        self.scale.aim(1.0);
    }

    /// Freeze the press spring in place after a successful tile launch so Home stops
    /// ticking/presenting `press` frames while waiting for `FOCUS_LOST` (which restores
    /// the tile cleanly into the canvas without presenting).
    pub fn freeze(&mut self) {
        self.scale = Motion::at(self.scale.value);
    }

    /// Return the pooled tile canvas when the press finishes.
    pub fn into_canvas(self) -> Canvas {
        self.sprite
    }

    pub fn moving(&self) -> bool {
        self.scale.moving()
    }

    /// Its size as last drawn and how fast it was changing (a part of its size a second): a
    /// press of the same tile again goes on from there.
    pub fn size(&self) -> (f32, f32) {
        (self.scale.value, self.scale.velocity)
    }

    /// Over: let go and back at its size.
    pub fn over(&self) -> bool {
        !self.down && !self.scale.moving()
    }

    /// One frame into `out`: the ground of its box and the tile at its size of the moment.
    pub fn frame(&mut self, out: &mut Canvas, now: Instant) {
        self.scale.advance(now, &tokens::spring::PRESS, REST);
        self.drawn = now;
        crate::land::scaled(out, &self.sprite, self.rect, self.scale.value, fp::g().chassis);
    }
}

/// The tile `i` on its own in its full box, in its pressed tones or its own (hold.rs).
pub fn sprite_of(home: &Home, s: &State, i: usize, rect: Rect, pressed: bool) -> Option<Canvas> {
    let mut sprite = Canvas::new(rect.width().max(1) as usize, rect.height().max(1) as usize);
    draw_sprite_in(home, s, i, &mut sprite, pressed).then_some(sprite)
}

/// Draw tile `i` into `sprite` (in its full box), in its pressed tones or its own, with no
/// `State::clone()`.
fn draw_sprite_in(home: &Home, s: &State, i: usize, sprite: &mut Canvas, pressed: bool) -> bool {
    let Some(cell) = home.cell(i) else { return false };
    sprite.reset_clip();
    let all = sprite.bounds();
    sprite.fill(all, fp::g().chassis);
    // (pressed, Home draws its tile already smaller: here it is drawn in its full box)
    home.draw_tile_with(sprite, s, i, all, cell, all, pressed);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The press goes down to pressScale on the press spring (0.9 damping: all but no swing),
    /// and comes back up from where it is when let go, with its speed (home-10).
    #[test]
    fn a_press_goes_down_on_the_press_spring_and_comes_back() {
        let _look = violet::faceplate::look::hold_worn();
        // a tile 160 × 160 logical: 2 off each edge of 160
        let r = Rect::new(0, 0, fp::px(160.0), fp::px(160.0));
        let k = rest(r);
        assert!((k - 156.0 / 160.0).abs() < 1e-6, "{k}");
        // a small row clamps to 0.9 … 0.99
        assert_eq!(rest(Rect::new(0, 0, fp::px(400.0), fp::px(400.0))), 0.99);
        let mut m = Motion::at(1.0);
        m.to(k, 0.0);
        let mut least = 1.0f32;
        let mut at = None;
        for f in 1..60 {
            m.step(1.0 / 60.0, &tokens::spring::PRESS, REST);
            least = least.min(m.value);
            if at.is_none() && (m.value - k).abs() < 0.1 * (1.0 - k) {
                at = Some(f);
            }
        }
        // down within about the spring's response (0.16 s), not in one frame
        assert!(at.is_some_and(|f| (3..=12).contains(&f)), "{at:?}");
        // (a damping of 0.9 swings past by a thousandth of its way at most: it rests first)
        assert!(least > k - 0.002 * (1.0 - k), "{least}");
        assert!(!m.moving() && m.value == k);
        // let go half way down: it turns back from there with the speed it had
        let mut m = Motion::at(1.0);
        m.to(k, 0.0);
        m.step(0.03, &tokens::spring::PRESS, REST);
        let (at, speed) = (m.value, m.velocity);
        assert!(speed < 0.0);
        m.aim(1.0);
        assert_eq!((m.value, m.velocity), (at, speed));
        m.step(1.0 / 120.0, &tokens::spring::PRESS, REST);
        assert!(m.value < at, "it goes on down a moment before it turns: {} {at}", m.value);
    }

    #[test]
    fn press_reuses_pooled_canvas_and_releases_in_place() {
        let _look = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::settings_from(&[]));
        let mut s = crate::pull::tests::state();
        let mut home = Home::new();
        home.arrange(&s.apps);
        let r = home.tile_rect(0).unwrap();
        let mut stage = crate::glide::Stage::default();
        let pooled = Canvas::new(r.width() as usize, r.height() as usize);
        let ptr = pooled.px.as_ptr();
        stage.keep(pooled);
        s.pressed = Some(0);
        let mut p = Press::start_in(&home, &s, 0, 1.0, 0.0, &mut stage).expect("press");
        assert_eq!(p.sprite.px.as_ptr(), ptr, "Press::start_in reuses pooled canvas");
        s.pressed = None;
        p.release(&home, &s);
        assert_eq!(p.sprite.px.as_ptr(), ptr, "Press::release redraws sprite in place");
        stage.keep(p.into_canvas());
        assert_eq!(stage.canvas(r.width() as usize, r.height() as usize).px.as_ptr(), ptr, "canvas returned to pool");
    }

    #[test]
    fn press_freeze_stops_motion_while_keeping_tile_for_focus_lost_restore() {
        let _look = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::settings_from(&[]));
        let mut s = crate::pull::tests::state();
        let mut home = Home::new();
        home.arrange(&s.apps);
        let mut stage = crate::glide::Stage::default();
        s.pressed = Some(0);
        let mut p = Press::start_in(&home, &s, 0, 1.0, 0.0, &mut stage).expect("press");
        assert!(p.down && p.moving());
        p.freeze();
        assert!(!p.moving(), "frozen press must stop ticking/presenting");
        assert!(p.down && !p.over(), "frozen press stays alive until FOCUS_LOST restores the tile");
        stage.keep(p.into_canvas());
    }
}
