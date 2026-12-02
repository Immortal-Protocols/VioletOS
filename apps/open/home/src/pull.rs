//! Receding tiles, arriving search results and the separately sliding keyboard.
use crate::{
    bento::{Home, FIELD_Y, GRID_Y},
    ui::State,
};
use std::time::Instant;
use violet::{
    canvas::mix_w,
    faceplate::{
        self as fp, palette,
        tokens::{gesture, spring},
    },
    Canvas, Fonts, Rect, H, W,
};

const REACH: f32 = 280.;
pub fn area() -> Rect {
    Rect::new(0, fp::px(GRID_Y), W as i32, H as i32)
}
fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

pub struct Pull {
    tiles: Canvas,
    results: Option<Canvas>,
    pub position: f32,
    velocity: f32,
    pub target: Option<f32>,
    keyboard: f32,
    keyboard_velocity: f32,
    last: Instant,
}

impl Pull {
    pub fn begin(home: &mut Home, state: &State, fonts: &Fonts, presented: &Canvas) -> Self {
        let opened = home.searching;
        let mut tiles = Canvas::new(W, H);
        let results = if opened {
            let mut results = Canvas::new(W, H);
            results.copy_rows(presented, area().y0, H as i32);
            home.searching = false;
            home.draw(&mut tiles, fonts, state, area());
            home.searching = true;
            Some(results)
        } else {
            tiles.copy_rows(presented, area().y0, H as i32);
            if let Some(rect) = state.pressed.and_then(|i| home.tile_rect(i)) {
                let mut released = state.clone();
                released.pressed = None;
                home.draw(&mut tiles, fonts, &released, rect);
            }
            None
        };
        let p = if opened { 1. } else { 0. };
        Self {
            tiles,
            results,
            position: p,
            velocity: 0.,
            target: None,
            keyboard: p,
            keyboard_velocity: 0.,
            last: Instant::now(),
        }
    }
    pub fn follow(&mut self, distance: f32) {
        self.target = None;
        self.position = (distance / REACH).clamp(0., 1.);
    }
    pub fn release(&mut self, speed: f32) {
        let projected =
            speed * gesture::DECELERATION_FAST / (1000. * (1. - gesture::DECELERATION_FAST));
        let open = self.position + projected / REACH > 0.42;
        self.settle(open, if open { 0. } else { speed / REACH })
    }
    pub fn settle(&mut self, open: bool, velocity: f32) {
        self.target = Some(if open { 1. } else { 0. });
        self.velocity = velocity;
        self.last = Instant::now();
    }
    pub fn step(&mut self) -> bool {
        let Some(target) = self.target else {
            return false;
        };
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f32().min(0.064);
        self.last = now;
        let w = std::f32::consts::TAU / spring::SHEET.response;
        let decay = (-w * dt).exp();
        let step = |position: &mut f32, velocity: &mut f32| {
            let delta = *position - target;
            let c = *velocity + w * delta;
            *position = target + (delta + c * dt) * decay;
            *velocity = (*velocity - w * c * dt) * decay;
            if (*position - target).abs() < 0.002 && velocity.abs() < 0.04 {
                *position = target;
                *velocity = 0.;
            }
        };
        // The reference focuses the field only after accepting the pull.
        // That focus starts a separate sheet spring for the keyboard.
        step(&mut self.position, &mut self.velocity);
        step(&mut self.keyboard, &mut self.keyboard_velocity);
        self.position == target && self.keyboard == target
    }
    pub fn draw(&mut self, cv: &mut Canvas, home: &mut Home, state: &State, fonts: &Fonts) {
        let top = area().y0 as usize;
        let p = self.position.clamp(0., 1.);
        let chassis = palette::CHASSIS;
        let scale = 1. - 0.06 * p;
        let tile_alpha = (256. * (1. - smoothstep(0.05, 0.6, p))).round() as u32;
        let found_alpha = (256. * smoothstep(0.4, 1., p)).round() as u32;
        let bar_alpha = (256. * smoothstep(0.05, 0.55, p)).round() as u32;
        let bar_offset = fp::px((1. - p) * 64.) as usize;
        let bar_bottom = fp::px(FIELD_Y + fp::tokens::size::CONTROL_MD) as usize;
        if self.results.is_none() && (bar_alpha > 0 || found_alpha > 0 || self.keyboard > 0.) {
            let mut results = Canvas::new(W, H);
            let saved = home.searching;
            home.searching = true;
            home.draw(&mut results, fonts, state, area());
            home.searching = saved;
            self.results = Some(results);
        }
        let offset = fp::px((1. - smoothstep(0.2, 1., p)) * 16.) as usize;
        let kb_top = violet::keyboard::TOP as usize;
        let kb_offset = ((H - kb_top) as f32 * (1. - self.keyboard.clamp(0., 1.))).round() as usize;
        let anchor = (H as f32 - top as f32) * 0.2 + top as f32;
        let xmap: [usize; W] = std::array::from_fn(|x| {
            let sx = ((x as f32 + 0.5 - W as f32 * 0.5) / scale + W as f32 * 0.5).floor();
            if sx >= 0. && sx < W as f32 {
                sx as usize
            } else {
                W
            }
        });
        for y in top..H {
            let row = &mut cv.px[y * W..(y + 1) * W];
            if y >= kb_top + kb_offset {
                let start = (y - kb_offset) * W;
                row.copy_from_slice(&self.results.as_ref().unwrap().px[start..start + W]);
                continue;
            }
            let sy = ((y as f32 + 0.5 - anchor - 14. * fp::SCALE * p) / scale + anchor).floor();
            if tile_alpha > 0 && sy >= top as f32 && sy < H as f32 {
                let start = sy as usize * W;
                for (dest, &x) in row.iter_mut().zip(&xmap) {
                    *dest = if x >= W {
                        chassis
                    } else if tile_alpha == 256 {
                        self.tiles.px[start + x]
                    } else {
                        mix_w(chassis, self.tiles.px[start + x], tile_alpha)
                    };
                }
            } else {
                row.fill(chassis);
            }
            if bar_alpha > 0 && y + bar_offset < bar_bottom {
                let start = (y + bar_offset) * W;
                for (dest, &src) in row
                    .iter_mut()
                    .zip(&self.results.as_ref().unwrap().px[start..start + W])
                {
                    if src != chassis {
                        *dest = mix_w(*dest, src, bar_alpha);
                    }
                }
            }
            if found_alpha > 0 && y >= bar_bottom + offset && y - offset < kb_top {
                let start = (y - offset) * W;
                for (dest, &src) in row
                    .iter_mut()
                    .zip(&self.results.as_ref().unwrap().px[start..start + W])
                {
                    if src != chassis {
                        *dest = mix_w(*dest, src, found_alpha);
                    }
                }
            }
        }
    }
}
