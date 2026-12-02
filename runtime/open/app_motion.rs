//! Interactive Home transition in output pixels. Only application surfaces are sampled.
#[allow(dead_code)]
#[path = "../../apps/lib/violet/src/faceplate/tokens.rs"]
mod tokens;
use tokens::{gesture, spring};

pub const W: i32 = 720;
pub const H: i32 = 1600;
pub const EDGE: i32 = (gesture::EDGE_WIDTH * tokens::device::HANDSET.scale) as i32;
const TRAVEL: f32 = H as f32 * 0.7;

#[derive(Clone, Copy)]
pub struct Tile {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
impl Tile {
    pub fn read(words: &mut core::str::SplitWhitespace<'_>) -> Option<Self> {
        let mut next = || words.next()?.parse().ok();
        let tile = Self {
            x: next()?,
            y: next()?,
            w: next()?,
            h: next()?,
        };
        (tile.x >= 0
            && tile.x < W
            && tile.y > -H
            && tile.y < H
            && tile.w > 0
            && tile.w <= W - tile.x
            && tile.h > 0
            && tile.h <= H)
            .then_some(tile)
    }
    pub const fn fallback() -> Self {
        Self {
            x: W / 2 - 80,
            y: H / 2 - 80,
            w: 160,
            h: 160,
        }
    }
    pub fn at(self, p: f32) -> Self {
        let lerp = |a: f32, b: f32| a + (b - a) * p;
        let scale = lerp(self.w as f32 / W as f32, 1.0);
        let visible = lerp(self.h as f32 * W as f32 / self.w as f32, H as f32);
        let round = |n: f32| (n + if n < 0.0 { -0.5 } else { 0.5 }) as i32;
        Self {
            x: round(lerp(self.x as f32, 0.0)),
            y: round(lerp(self.y as f32, 0.0)),
            w: round(W as f32 * scale).max(1),
            h: round(visible * scale).max(1),
        }
    }
}

#[derive(Clone, Copy)]
struct Contact {
    start: i32,
    start_p: f32,
    samples: [(i32, u64); 32],
    count: usize,
}
impl Contact {
    fn new(y: i32, p: f32, now: u64) -> Self {
        let mut contact = Self {
            start: y,
            start_p: p,
            samples: [(0, 0); 32],
            count: 0,
        };
        contact.add(y, now);
        contact
    }
    fn add(&mut self, y: i32, now: u64) {
        let window = (gesture::VELOCITY_WINDOW * 1_000_000.0) as u64;
        while self.count > 0
            && (now.saturating_sub(self.samples[0].1) > window || self.count == self.samples.len())
        {
            self.samples.copy_within(1..self.count, 0);
            self.count -= 1;
        }
        self.samples[self.count] = (y, now);
        self.count += 1;
    }
    fn velocity(&self) -> f32 {
        let (y, t) = self.samples[0];
        let (last_y, last_t) = self.samples[self.count - 1];
        if last_t <= t {
            return 0.0;
        }
        (last_y - y) as f32 * 1e9 / (last_t - t) as f32 / TRAVEL
    }
}

#[derive(Clone, Copy)]
pub struct Motion {
    pub owner: u32,
    pub tile: Tile,
    pub p: f32,
    pub goal: f32,
    pub dirty: bool,
    pub last_draw: Option<u64>,
    contact: Option<Contact>,
    velocity: f32,
    stepped: u64,
    thrown: bool,
}
impl Motion {
    pub fn opening(owner: u32, tile: Tile, now: u64) -> Self {
        Self {
            owner,
            tile,
            p: 0.0,
            goal: 1.0,
            dirty: true,
            last_draw: None,
            contact: None,
            velocity: 0.0,
            stepped: now,
            thrown: false,
        }
    }
    pub fn wait_for_surface(&mut self, now: u64) {
        self.stepped = now;
    }
    pub fn grab(&mut self, y: i32, now: u64) {
        self.contact = Some(Contact::new(y, self.p, now));
        self.velocity = 0.0;
        self.stepped = now;
    }
    pub fn dragging(&self) -> bool {
        self.contact.is_some()
    }
    pub fn moved(&mut self, y: i32, now: u64) {
        if let Some(c) = self.contact.as_mut() {
            c.add(y, now);
            let p = (c.start_p + (y - c.start) as f32 / TRAVEL).clamp(0.02, 1.04);
            self.dirty |= p != self.p;
            self.p = p;
        }
    }
    pub fn release(&mut self, y: i32, now: u64) {
        let Some(mut c) = self.contact.take() else {
            return;
        };
        c.add(y, now);
        self.velocity = c.velocity();
        let d = gesture::DECELERATION_FAST;
        let projected = self.p + self.velocity * d / (1000.0 * (1.0 - d));
        self.goal = if projected < 0.6 { 0.0 } else { 1.0 };
        self.thrown = self.goal == 1.0 || self.velocity.abs() > 0.5;
        self.stepped = now;
        self.dirty = true;
    }
    pub fn advance(&mut self, now: u64) -> bool {
        if self.dragging() {
            return false;
        }
        let seconds = now.saturating_sub(self.stepped) as f32 * 1e-9;
        self.stepped = now;
        let cfg = if self.thrown {
            spring::THROW
        } else {
            spring::MOVE
        };
        // Integrate the same unit-mass spring in short substeps, independently of display cadence.
        let steps = (seconds * 1000.0) as usize + 1;
        if steps > 1000 {
            self.p = self.goal;
            self.velocity = 0.0;
        } else {
            let dt = seconds / steps as f32;
            for _ in 0..steps {
                let a = (self.goal - self.p) * cfg.stiffness - self.velocity * cfg.damping;
                let mid_v = self.velocity + 0.5 * dt * a;
                let mid_p = self.p + 0.5 * dt * self.velocity;
                self.velocity += dt * ((self.goal - mid_p) * cfg.stiffness - mid_v * cfg.damping);
                self.p += dt * mid_v;
            }
        }
        self.dirty = true;
        let done = (self.goal - self.p).abs() < 0.001 && self.velocity.abs() < 0.01;
        if done {
            self.p = self.goal;
        }
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn opened() -> Motion {
        let mut m = Motion::opening(1, Tile::fallback(), 0);
        m.p = 1.0;
        m
    }
    #[test]
    fn a_cold_open_starts_with_the_first_surface_frame() {
        let mut m = Motion::opening(1, Tile::fallback(), 0);
        m.wait_for_surface(2_000_000_000);
        assert!(!m.advance(2_016_000_000));
        assert!(m.p > 0.0 && m.p < 0.1);
    }
    #[test]
    fn first_move_and_velocity_survive_release() {
        let mut m = opened();
        m.grab(1590, 0);
        m.moved(1588, 1_000_000);
        assert!(m.p < 1.0);
        m.moved(1460, 16_000_000);
        m.release(1460, 18_000_000);
        assert_eq!(m.goal, 0.0);
        for i in 1..90 {
            m.advance(18_000_000 + i * 16_666_667);
        }
        assert_eq!(m.p, 0.0);
    }
    #[test]
    fn a_paused_short_drag_returns_to_the_app() {
        let mut m = opened();
        m.grab(1590, 0);
        m.moved(1500, 20_000_000);
        m.release(1500, 220_000_000);
        assert_eq!(m.goal, 1.0);
        m.advance(2_000_000_000);
        assert_eq!(m.p, 1.0);
    }
}
