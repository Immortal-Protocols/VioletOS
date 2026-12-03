//! An application closing lands in its tile (runtime/open/app_motion.rs, device.rs
//! `motion_tick`), as an app on the iPhone settles into its icon: the tile gives way under it
//! by a few percent and comes back, and the phone's motor answers the landing (the runtime
//! plays it on that frame).
//!
//! The runtime knows where the tile is from Home's own list (`publish`): every tile and where
//! it stands, written whenever something comes in front of Home, so the app goes back to the
//! tile as Home shows it now (scrolled, resized in edit mode, a row or a tile), whichever way
//! the app was opened. The frame it lands, the runtime tells Home (a lifecycle event,
//! `LANDED`): x and y the tile's middle, `code` how far it gives way in ten-thousandths.
//!
//! What it costs: the tile is drawn once on its own (glide.rs `draw_alone`); each frame its
//! pixels are set smaller about its middle within its own box, nothing else of Home is drawn.
use std::time::Instant;

use crate::bento::Home;
use crate::ui::State;
use violet::{Canvas, Rect};

/// The lifecycle value of the landing (runtime/open/device.rs `LIFECYCLE_LANDED`).
pub const LANDED: i32 = 6;
/// Where the runtime reads Home's tiles (runtime/open/device.rs `HOME_TILES`; Home's manifest
/// lets it write there).
pub const TILES: &str = "/tmp/.home-tiles";
/// How fast the tile gives way and comes back (1/s), the runtime's `LAND_OMEGA`: a critically
/// damped spring struck by the landing, at its deepest after 45 ms, no swing past its size.
const OMEGA: f32 = 22.0;
/// When it is over (s): a quarter of a pixel from its size on a tile 330 high, a few percent
/// deep (then it is drawn whole).
const SETTLE: f32 = 0.30;
/// The most it may give way, whatever the runtime says.
const MOST: f32 = 0.05;

/// Home's tiles as the runtime reads them: "/apps/NAME x y w h" a line, device pixels.
pub fn list(home: &Home, s: &State) -> String {
    let mut out = String::new();
    for (i, app) in s.apps.iter().enumerate() {
        if app.name.starts_with(crate::edit::SUGGEST) || home.gone.as_deref() == Some(app.name.as_str()) {
            continue;
        }
        if let Some(r) = home.tile_rect(i) {
            out.push_str(&format!("{} {} {} {} {}\n", app.path(), r.x0, r.y0, r.width(), r.height()));
        }
    }
    out
}

/// Tell the runtime where every tile stands now.
pub fn publish(home: &Home, s: &State) {
    // (on the Mac too: the host's scenes of the landing read it, tools/faceplate_scenes_home30.py)
    if let Err(err) = std::fs::write(TILES, list(home, s)) {
        println!("home: tiles not told: {err}");
    }
}

/// How far the tile has given way `t` s after the landing, for a deepest `depth`: the impulse
/// response of a critically damped spring, depth · e · ωt · e^(−ωt).
pub fn give(depth: f32, t: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    let x = OMEGA * t;
    depth * std::f32::consts::E * x * (-x).exp()
}

pub struct Landing {
    pub name: String,
    pub rect: Rect,
    sprite: Canvas,
    began: Instant,
    depth: f32,
    /// the last frame drawn
    pub drawn: Instant,
    /// frames, the time drawing them and the longest, for the log ("home: landing")
    frames: u32,
    drawing: std::time::Duration,
    longest: std::time::Duration,
}

impl Landing {
    /// The app landed in the tile whose middle is (`x`, `y`): the tile there, if it is the same
    /// (its middle within two pixels: Home did not move it meanwhile).
    pub fn start(home: &Home, s: &State, x: i32, y: i32, code: u16) -> Option<Landing> {
        let i = home.hit(&s.apps, x, y).filter(|&i| i < s.apps.len())?;
        let rect = home.tile_rect(i)?;
        if ((rect.x0 + rect.x1) / 2 - x).abs() > 2 || ((rect.y0 + rect.y1) / 2 - y).abs() > 2 {
            return None;
        }
        let sprite = crate::glide::draw_alone(home, s, i, rect.width(), rect.height())?;
        let now = Instant::now();
        Some(Landing { name: s.apps[i].name.clone(), rect, sprite, began: now, depth: (code as f32 / 10_000.0).clamp(0.0, MOST), drawn: now, frames: 0, drawing: Default::default(), longest: Default::default() })
    }

    pub fn over(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.began).as_secs_f32() >= SETTLE
    }

    /// Its size at `now`, a part of its own.
    pub fn scale(&self, now: Instant) -> f32 {
        1.0 - give(self.depth, now.saturating_duration_since(self.began).as_secs_f32())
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
            "home: landing in {} {}x{}, gave {:.1} %, {} frames, drawn avg {:.1} ms, longest {:.1} ms",
            self.name,
            self.rect.width(),
            self.rect.height(),
            self.depth * 100.0,
            self.frames,
            self.drawing.as_secs_f64() * 1000.0 / self.frames.max(1) as f64,
            self.longest.as_secs_f64() * 1000.0
        )
    }
}

/// `sprite` (the size of `rect`) into `out` at `rect`, `k` times its size about its middle,
/// sampled between pixels; the rest of the box is `ground`.
pub fn scaled(out: &mut Canvas, sprite: &Canvas, rect: Rect, k: f32, ground: u32) {
    let area = rect.intersect(Rect::new(0, 0, out.w as i32, out.h as i32));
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
    let cols: Vec<i32> = (area.x0..area.x1).map(|x| at(x - rect.x0, w)).collect();
    // a sample outside the sprite is the ground (its edge is then softened into it)
    let px = |sx: i32, sy: i32| -> u32 {
        if sx < 0 || sy < 0 || sx >= w || sy >= h { ground } else { sprite.px[(sy * w + sx) as usize] }
    };
    for y in area.y0..area.y1 {
        let fy = at(y - rect.y0, h);
        let (sy, wy) = (fy >> 8, (fy & 255) as u32);
        let row = y as usize * out.w;
        for (n, x) in (area.x0..area.x1).enumerate() {
            let fx = cols[n];
            let (sx, wx) = (fx >> 8, (fx & 255) as u32);
            let top = violet::canvas::mix_w(px(sx, sy), px(sx + 1, sy), wx);
            let bottom = violet::canvas::mix_w(px(sx, sy + 1), px(sx + 1, sy + 1), wx);
            out.px[row + x as usize] = violet::canvas::mix_w(top, bottom, wy);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tile_gives_way_a_few_percent_and_is_whole_again_within_a_quarter_second() {
        let depth = 0.03;
        let deepest = (1..300).map(|ms| give(depth, ms as f32 / 1000.0)).fold(0.0f32, f32::max);
        assert!((deepest - depth).abs() < 2e-4, "deepest {deepest}");
        // at its deepest about 45 ms after the landing
        let at = (1..300).max_by(|a, b| give(depth, *a as f32 / 1000.0).total_cmp(&give(depth, *b as f32 / 1000.0))).unwrap();
        assert!((40..=50).contains(&at), "{at} ms");
        // never larger than it is (no swing past its size), and within a third of a pixel of
        // a tile 330 high by 250 ms
        assert!((0..1000).all(|ms| give(depth, ms as f32 / 1000.0) >= 0.0));
        assert!(give(depth, 0.25) * 330.0 < 0.75, "{}", give(depth, 0.25) * 330.0);
        assert!(give(depth, SETTLE) * 330.0 < 0.34);
        assert_eq!(give(depth, 0.0), 0.0, "it starts from its own size");
    }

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
            launch_error: None,
            notice: None,
            can_lock: false,
            shield: Default::default(),
            wifi: crate::ui::WifiStatus::Off,
            battery: -1,
            charging: false,
            listening: false,
            agent: Default::default(),
            anim_tick: 0,
            row_scroll: [0; crate::ui::CATEGORY_COUNT],
            sheet: None,
        };
        s.apps.push(crate::ui::App { name: format!("{}community", crate::edit::SUGGEST), title: "Community".into() });
        home.arrange(&s.apps);
        let text = list(&home, &s);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), s.apps.len() - 1, "no line for a suggestion: {text}");
        for (i, line) in lines.iter().enumerate() {
            let r = home.tile_rect(i).unwrap();
            assert_eq!(*line, format!("/apps/{} {} {} {} {}", s.apps[i].name, r.x0, r.y0, r.width(), r.height()));
        }
        // scrolled, the tiles are told where they are now
        home.scroll = 40.0;
        let moved = list(&home, &s);
        let first = home.tile_rect(0).unwrap();
        assert!(moved.lines().next().unwrap().ends_with(&format!("{} {} {} {}", first.x0, first.y0, first.width(), first.height())));
        assert_ne!(moved, text);
    }
}
