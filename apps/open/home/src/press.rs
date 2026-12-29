//! A tile pressed (the reference's `pressable`, src/motion/gesture.js; fp-app): the whole tile,
//! its box, its name and its picture, goes down to `pressScale(side)` of its size on the press
//! spring (0.16 s, damping 0.9) and comes back on it when the finger lifts or leaves it, from
//! where it is with the speed it has. Its tones change at once, as `[data-pressed]` does.
//!
//! What it costs: the tile is drawn once on its own in its pressed tones (and once more in its
//! own when it is let go); each frame its pixels are set at its size of the moment about its
//! middle within its own box (land.rs `scaled`), nothing else of Home is drawn.
//!
//! And a tile whose application comes home takes it (`caught`): it gives by a hundredth of its size as
//! the window lands in it, and settles, once and without a swing. (It gave by three and swung back, and
//! the tiles round it moved too. 25 December, the owner: "all the apps are gliding in the center … not
//! really smooth and the easing too extreme".)
use std::time::Instant;

use crate::bento::Home;
use crate::ui::State;
use violet::faceplate::{self as fp, spring::Motion, tokens};
use violet::{Canvas, Rect};

/// Its size rests within this of where it is going.
const REST: f32 = 0.0005;
/// How it takes its application: so fast it gives (a part of its size a second; 1.2 hundredths of it at
/// the most: two pixels at each side of a tile), and how it comes back: critically damped.
const CAUGHT: f32 = -0.6;
const COMES_BACK: tokens::Spring = fp::spring::spring(0.34, 1.0);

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
    by: &'static tokens::Spring,
    /// the finger is still on it
    pub down: bool,
    /// the last frame drawn
    pub drawn: Instant,
}

impl Press {
    /// The tile `i` was pressed (`s.pressed` is it): it goes down from `from`, its size now, at
    /// `speed` (a part of its size a second: a tile still taking its landing hands over the
    /// way it is going). Takes its tile canvas from `stage` instead of allocating fresh memory.
    pub fn start_in(home: &Home, s: &State, i: usize, from: f32, speed: f32, stage: &mut crate::stage::Stage) -> Option<Press> {
        let rect = home.tile_rect(i)?;
        let (w, h) = (rect.width().max(1) as usize, rect.height().max(1) as usize);
        let mut sprite = stage.canvas(w, h);
        if !draw_sprite_in(home, s, i, &mut sprite, s.pressed == Some(i)) {
            stage.keep(sprite);
            return None;
        }
        let mut scale = Motion::at(from);
        scale.to(rest(rect), speed);
        Some(Press { name: s.apps[i].name.clone(), rect, sprite, scale, by: &tokens::spring::PRESS, down: true, drawn: Instant::now() })
    }

    /// The application of tile `i` has just come home into it.
    pub fn caught(home: &Home, s: &State, i: usize, stage: &mut crate::stage::Stage) -> Option<Press> {
        let mut p = Press::start_in(home, s, i, 1.0, 0.0, stage)?;
        (p.down, p.by) = (false, &COMES_BACK);
        p.scale.to(1.0, CAUGHT);
        Some(p)
    }

    /// The finger lifted or left it: its own tones again at once (reusing the existing canvas
    /// in place), and back to its size from where it is, keeping its speed.
    pub fn release(&mut self, home: &Home, s: &State) {
        (self.down, self.by) = (false, &tokens::spring::PRESS);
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

    /// Where it stands on the glass, as last drawn: the window of its application comes out of there
    /// (runtime/open/app_motion.rs `Motion::opening`).
    pub fn stands(&self) -> Rect {
        let r = self.rect;
        let by = |len: i32| (len as f32 * (1.0 - self.scale.value.clamp(0.5, 1.0)) / 2.0).round() as i32;
        let (x, y) = (by(r.width()), by(r.height()));
        Rect::new(r.x0 + x, r.y0 + y, r.x1 - x, r.y1 - y)
    }

    /// Over: let go and back at its size.
    pub fn over(&self) -> bool {
        !self.down && !self.scale.moving()
    }

    /// One frame into `out`: the ground of its box and the tile at its size of the moment.
    pub fn frame(&mut self, out: &mut Canvas, now: Instant) {
        self.scale.advance(now, self.by, REST);
        self.drawn = now;
        crate::land::scaled(out, &self.sprite, self.rect, self.scale.value, fp::g().chassis);
    }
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

    /// It gives by a hundredth or so and never by more than one and a half, comes back once, never past its own size, and rests within half a
    /// second; and no picture of it differs from the one before by as much as a pixel and a half at a tile's edge.
    #[test]
    fn a_tile_takes_its_application_with_one_soft_settle() {
        for hz in [60.0, 90.0] {
            let mut m = Motion::at(1.0);
            m.to(1.0, CAUGHT);
            let mut was = vec![1.0f32];
            while m.moving() && was.len() < 120 {
                m.step(1.0 / hz, &COMES_BACK, REST);
                was.push(m.value);
            }
            let least = was.iter().copied().fold(1.0, f32::min);
            assert!((0.985..0.992).contains(&least), "{least}");
            assert!(was.iter().all(|v| *v <= 1.0) && m.value == 1.0, "{was:?}");
            assert!(was.len() as f32 / hz < 0.5, "{} frames at {hz}", was.len());
            let turns = was.windows(3).filter(|w| (w[1] - w[0]) * (w[2] - w[1]) < 0.0).count();
            assert_eq!(turns, 1, "down, and up again: {was:?}");
            assert!(was.windows(2).all(|w| (w[1] - w[0]).abs() * 332.0 / 2.0 < 1.5), "{was:?}");
        }
    }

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

    /// The runtime is told where the pressed tile stands, not its place: what is seen of it there.
    #[test]
    fn an_opening_begins_where_the_pressed_tile_stands() {
        let _look = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::settings_from(violet::faceplate::look::PHONE_BASE));
        let mut s = crate::pull::tests::state();
        let mut home = Home::new();
        home.arrange(&s.apps);
        s.pressed = Some(0);
        let mut p = Press::start_in(&home, &s, 0, 1.0, 0.0, &mut crate::stage::Stage::default()).expect("press");
        assert_eq!(p.stands(), p.rect, "not down yet");
        let mut c = Canvas::new(violet::W, violet::H);
        let (began, r) = (Instant::now(), p.rect);
        for (frame, least) in [(3u64, 0), (30, 3)] {
            for k in 1..=frame {
                p.frame(&mut c, began + std::time::Duration::from_millis(16 * (frame * 100 + k)));
            }
            let (at, ground) = (p.stands(), fp::g().chassis & 0xff_ffff);
            let (mx, my) = ((r.x0 + r.x1) / 2, (r.y0 + r.y1) / 2);
            let tile = |x: i32, y: i32| c.px[y as usize * c.w + x as usize] & 0xff_ffff != ground;
            let seen = Rect::new((r.x0..mx).find(|&x| tile(x, my)).unwrap(), (r.y0..my).find(|&y| tile(mx, y)).unwrap(), (mx..r.x1).rev().find(|&x| tile(x, my)).unwrap() + 1, (my..r.y1).rev().find(|&y| tile(mx, y)).unwrap() + 1);
            for (a, b) in [(at.x0, seen.x0), (at.y0, seen.y0), (at.x1, seen.x1), (at.y1, seen.y1)] {
                assert!((a - b).abs() <= 1, "after {frame} frames: {at:?} for {seen:?}");
            }
            assert!(at.x0 >= r.x0 + least && at.x0 <= r.x0 + 5, "{at:?} in {r:?} (the runtime takes at most 5 for its place: PRESSED)");
        }
        // let go it is still there: no frame has been drawn since
        let was = p.stands();
        s.pressed = None;
        p.release(&home, &s);
        assert_eq!(p.stands(), was);
    }

    #[test]
    fn press_reuses_pooled_canvas_and_releases_in_place() {
        let _look = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::settings_from(&[]));
        let mut s = crate::pull::tests::state();
        let mut home = Home::new();
        home.arrange(&s.apps);
        let r = home.tile_rect(0).unwrap();
        let mut stage = crate::stage::Stage::default();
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
        let mut stage = crate::stage::Stage::default();
        s.pressed = Some(0);
        let mut p = Press::start_in(&home, &s, 0, 1.0, 0.0, &mut stage).expect("press");
        assert!(p.down && p.moving());
        p.freeze();
        assert!(!p.moving(), "frozen press must stop ticking/presenting");
        assert!(p.down && !p.over(), "frozen press stays alive until FOCUS_LOST restores the tile");
        stage.keep(p.into_canvas());
    }
}
