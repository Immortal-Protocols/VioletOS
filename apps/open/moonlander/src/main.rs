//! MOON LANDER — Neon-Violet Direct-Touch Lunar Descent for VioletOS.
//! Full-screen 720x1600 arcade flight: touch & drag anywhere to vector thrust.
use std::f32::consts::PI;
use std::time::{Duration, Instant};
use violet::{
    device::{FOCUS_LOST, LIFECYCLE, TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP},
    mix, rgb, Canvas, Color, Fonts, Rect, Screen,
};

const W: i32 = 720;
const H: i32 = 1600;
const WF: f32 = W as f32;

// Notch-safe top header ears (teardrop camera at x = 300..420, y = 0..84)
const HOME_BTN: Rect = Rect::new(24, 38, 174, 84);
const PAUSE_BTN: Rect = Rect::new(546, 38, 696, 84);

// Full-screen playfield — ZERO bottom buttons!
const PLAY_TOP: i32 = 194;
const PLAY_BOT: i32 = H;
const TERRAIN_SAMPLES: usize = 181; // 4 px across 720 px
const OVERLAY_BTN: Rect = Rect::new(136, 980, 584, 1082);

// Hypernova Neon-Violet Palette
const BG_TOP: Color = rgb(7, 6, 18);
const BG_MID: Color = rgb(14, 8, 28);
const BG_BOT: Color = rgb(24, 11, 44);
const GRID_COL: Color = rgb(40, 20, 74);

const VIOLET: Color = rgb(174, 92, 255);
const VIOLET_DIM: Color = rgb(92, 42, 160);
const CYAN: Color = rgb(64, 240, 255);
const MAGENTA: Color = rgb(255, 64, 176);
const GOLD: Color = rgb(255, 212, 72);
const CRIMSON: Color = rgb(255, 68, 92);
const LIME: Color = rgb(104, 255, 148);
const WHITE: Color = rgb(246, 244, 255);
const MUTED: Color = rgb(156, 144, 188);
const PANEL: Color = rgb(20, 13, 38);

const SECTOR_NAMES: [&str; 8] = [
    "TRANQUILITY",
    "TYCHO BASIN",
    "COPERNICUS",
    "SHACKLETON",
    "MARE ORIENTALE",
    "ARISTARCHUS",
    "CLAVIUS RIFT",
    "ARTEMIS POLE",
];

#[derive(Clone, Copy)]
struct Rng(u64);
impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed | 1)
    }
    fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        (x >> 32) as u32
    }
    fn f32(&mut self) -> f32 {
        (self.next_u32() as f32) / (u32::MAX as f32)
    }
    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.f32()
    }
}

#[derive(Clone, Copy)]
struct Pad {
    x0: f32,
    x1: f32,
    y: f32,
    mult: u32,
}
impl Pad {
    fn cx(&self) -> f32 {
        0.5 * (self.x0 + self.x1)
    }
    fn width(&self) -> f32 {
        self.x1 - self.x0
    }
}

#[derive(Clone, Copy)]
struct FuelOrb {
    x: f32,
    y: f32,
    taken: bool,
    phase: f32,
}

#[derive(Clone, Copy)]
struct Particle {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    life: f32,
    max_life: f32,
    size: f32,
    color: Color,
    kind: u8, // 0=plasma flame, 1=rcs/orb, 2=regolith dust, 3=debris, 4=shockwave
}

#[derive(Clone, Copy)]
struct Star {
    x: i32,
    y: i32,
    r: f32,
    phase: f32,
    tint: Color,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Title,
    Playing,
    Landed,
    Crashed,
    Paused,
}

#[derive(Clone, Copy)]
struct LandingSummary {
    grade: u8,
    pad_mult: u32,
    base_pts: u32,
    fuel_pts: u32,
    precision_pts: u32,
    total_pts: u32,
    v_touch: f32,
    h_touch: f32,
}

struct SaveData {
    best: u32,
    max_sector: u32,
    perfects: u32,
}
impl SaveData {
    fn load() -> Self {
        let raw = std::fs::read_to_string("/data/moonlander").unwrap_or_default();
        let mut parts = raw.split_whitespace();
        let best = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
        let max_sector = parts.next().and_then(|s| s.parse().ok()).unwrap_or(1);
        let perfects = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
        Self { best, max_sector, perfects }
    }
    fn save(&self) {
        let _ = std::fs::write(
            "/data/moonlander",
            format!("{} {} {}", self.best, self.max_sector, self.perfects),
        );
    }
}

struct Game {
    // Ship kinematics
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    angle: f32,
    omega: f32,
    fuel: f32,
    max_fuel: f32,
    gear_compress: f32,

    // Direct-touch vector thrust state
    touching: bool,
    touch_x: f32,
    touch_y: f32,
    anchor_x: f32, // where finger landed, for silky relative drag steering too!
    steer: f32,    // -1.0..1.0 desired tilt/lateral vector

    // Sector environment
    sector: u32,
    gravity: f32,
    wind: f32,
    terrain: [f32; TERRAIN_SAMPLES],
    far_ridge: [f32; TERRAIN_SAMPLES],
    pads: Vec<Pad>,
    orbs: Vec<FuelOrb>,
    stars: Vec<Star>,

    // Score & state
    score: u32,
    streak: u32,
    save: SaveData,
    mode: Mode,
    summary: Option<LandingSummary>,
    crash_reason: &'static str,

    time: f32,
    shake: f32,
    flash: f32,
    particles: Vec<Particle>,
    rng: Rng,

    // Pre-rendered neon-violet sector backdrop
    bg: Canvas,
}

fn push_p(particles: &mut Vec<Particle>, p: Particle) {
    if particles.len() < 240 {
        particles.push(p);
    }
}

fn sample_h(arr: &[f32; TERRAIN_SAMPLES], x: f32) -> f32 {
    let fx = (x / 4.0).clamp(0.0, (TERRAIN_SAMPLES - 1) as f32);
    let i0 = fx.floor() as usize;
    let i1 = (i0 + 1).min(TERRAIN_SAMPLES - 1);
    let t = fx - i0 as f32;
    arr[i0] * (1.0 - t) + arr[i1] * t
}

impl Game {
    fn new() -> Self {
        let save = SaveData::load();
        let mut g = Self {
            x: 160.0,
            y: 340.0,
            vx: 30.0,
            vy: 0.0,
            angle: 0.0,
            omega: 0.0,
            fuel: 100.0,
            max_fuel: 100.0,
            gear_compress: 0.0,
            touching: false,
            touch_x: 360.0,
            touch_y: 900.0,
            anchor_x: 360.0,
            steer: 0.0,
            sector: 1,
            gravity: 34.0,
            wind: 0.0,
            terrain: [1420.0; TERRAIN_SAMPLES],
            far_ridge: [1260.0; TERRAIN_SAMPLES],
            pads: Vec::new(),
            orbs: Vec::new(),
            stars: Vec::with_capacity(110),
            score: 0,
            streak: 0,
            save,
            mode: Mode::Title,
            summary: None,
            crash_reason: "",
            time: 0.0,
            shake: 0.0,
            flash: 0.0,
            particles: Vec::with_capacity(240),
            rng: Rng::new(0xA901_1011),
            bg: Canvas::new(W as usize, H as usize),
        };
        g.setup_sector(1);
        g.mode = Mode::Title;
        g
    }

    fn setup_sector(&mut self, sector: u32) {
        self.sector = sector;
        self.particles.clear();
        self.summary = None;
        self.crash_reason = "";
        self.gear_compress = 0.0;
        self.shake = 0.0;
        self.flash = 0.0;
        self.touching = false;
        self.steer = 0.0;

        let mut rng = Rng::new(0x51A7_1337u64.wrapping_mul(sector as u64 + 23));
        self.rng = Rng::new(0xC0FF_EE00u64 ^ (sector as u64 * 9973));

        // Escalating gravity & solar wind
        self.gravity = (34.0 + (sector.saturating_sub(1) as f32) * 4.2).min(64.0);
        self.wind = if sector <= 2 {
            0.0
        } else {
            let dir = if sector % 2 == 0 { 1.0 } else { -1.0 };
            dir * (4.5 + (sector.saturating_sub(2) as f32) * 2.4).min(18.0)
        };
        self.max_fuel = (110.0 - (sector.saturating_sub(1) as f32) * 2.5).max(80.0);
        self.fuel = self.max_fuel;

        // Starfield
        self.stars.clear();
        for i in 0..108 {
            let x = (rng.next_u32() % (W as u32 - 16) + 8) as i32;
            let y = (rng.next_u32() % 1160 + 180) as i32;
            let r = if i % 13 == 0 { 2.3 } else if i % 4 == 0 { 1.5 } else { 0.9 };
            let tint = match i % 5 {
                0 => CYAN,
                1 => VIOLET,
                2 => MAGENTA,
                3 => GOLD,
                _ => WHITE,
            };
            self.stars.push(Star { x, y, r, phase: rng.range(0.0, 6.28), tint });
        }

        // Far parallax neon-violet mountain silhouette
        let p1 = rng.range(0.0, 6.28);
        let p2 = rng.range(0.0, 6.28);
        let p3 = rng.range(0.0, 6.28);
        for i in 0..TERRAIN_SAMPLES {
            let t = i as f32 / (TERRAIN_SAMPLES - 1) as f32;
            let h = 1075.0
                + (t * 6.0 + p1).sin() * 62.0
                + (t * 13.5 + p2).cos() * 28.0
                + (t * 25.0 + p3).sin() * 14.0;
            self.far_ridge[i] = h.clamp(940.0, 1210.0);
        }

        // Foreground dramatic lunar canyon lifted ~170px so deep lunar bedrock at the bottom
        // gives your thumb natural, unobstructed room to touch & drag below the pads!
        let q1 = rng.range(0.0, 6.28);
        let q2 = rng.range(0.0, 6.28);
        let q3 = rng.range(0.0, 6.28);
        let amp = (76.0 + (sector.saturating_sub(1) as f32) * 13.0).min(140.0);
        for i in 0..TERRAIN_SAMPLES {
            let t = i as f32 / (TERRAIN_SAMPLES - 1) as f32;
            let mut y = 1225.0
                + (t * 5.0 + q1).sin() * amp
                + (t * 11.8 + q2).cos() * (amp * 0.44)
                + (t * 24.0 + q3).sin() * (amp * 0.16);
            if t < 0.08 {
                y -= (0.08 - t) * 480.0;
            } else if t > 0.92 {
                y -= (t - 0.92) * 480.0;
            }
            self.terrain[i] = y.clamp(985.0, 1345.0);
        }

        // Two glowing holographic pads sitting cleanly above the thumb zone
        self.pads.clear();
        let standard_w = (138.0 - (sector.saturating_sub(1) as f32) * 5.0).max(94.0);
        let bonus_w = (88.0 - (sector.saturating_sub(1) as f32) * 3.0).max(70.0);

        let left_is_safe = sector % 2 == 0;
        let safe_cx = if left_is_safe { rng.range(135.0, 280.0) } else { rng.range(440.0, 585.0) };
        let bonus_cx = if left_is_safe { rng.range(480.0, 605.0) } else { rng.range(115.0, 240.0) };

        let safe_y = sample_h(&self.terrain, safe_cx).clamp(1150.0, 1320.0);
        let bonus_y = (sample_h(&self.terrain, bonus_cx) - 46.0).clamp(1050.0, 1265.0);

        let safe_pad = Pad {
            x0: safe_cx - standard_w * 0.5,
            x1: safe_cx + standard_w * 0.5,
            y: safe_y,
            mult: 1 + (sector / 3).min(2),
        };
        let bonus_pad = Pad {
            x0: bonus_cx - bonus_w * 0.5,
            x1: bonus_cx + bonus_w * 0.5,
            y: bonus_y,
            mult: (3 + sector.min(4)).min(6),
        };
        self.carve_pad(safe_pad);
        self.carve_pad(bonus_pad);
        self.pads.push(safe_pad);
        self.pads.push(bonus_pad);

        // Floating glowing fuel/score orbs (Sector 1 gets 1 orb, Sector 2+ gets 2!)
        self.orbs.clear();
        let orb_count = if sector == 1 { 1 } else { 2 };
        for k in 0..orb_count {
            let ox = if k == 0 { rng.range(240.0, 480.0) } else { rng.range(140.0, 580.0) };
            let oy = rng.range(560.0 + k as f32 * 220.0, 820.0 + k as f32 * 200.0);
            self.orbs.push(FuelOrb { x: ox, y: oy, taken: false, phase: k as f32 * 2.1 });
        }

        // Launch position opposite safe pad
        let start_left = !left_is_safe;
        self.x = if start_left { 148.0 } else { 572.0 };
        self.y = 310.0;
        self.vx = if start_left { 36.0 + (sector as f32 * 2.5).min(20.0) } else { -(36.0 + (sector as f32 * 2.5).min(20.0)) };
        self.vy = 8.0;
        self.angle = if start_left { 0.14 } else { -0.14 };
        self.omega = 0.0;

        self.bake_background();
    }

    fn carve_pad(&mut self, p: Pad) {
        let margin = 32.0;
        for i in 0..TERRAIN_SAMPLES {
            let x = i as f32 * 4.0;
            if x >= p.x0 && x <= p.x1 {
                self.terrain[i] = p.y;
            } else if x >= p.x0 - margin && x < p.x0 {
                let t = (x - (p.x0 - margin)) / margin;
                let s = t * t * (3.0 - 2.0 * t);
                self.terrain[i] = self.terrain[i] * (1.0 - s) + p.y * s;
            } else if x > p.x1 && x <= p.x1 + margin {
                let t = (p.x1 + margin - x) / margin;
                let s = t * t * (3.0 - 2.0 * t);
                self.terrain[i] = self.terrain[i] * (1.0 - s) + p.y * s;
            }
        }
    }

    fn bake_background(&mut self) {
        let c = &mut self.bg;
        c.reset_clip();

        // Hypernova obsidian-to-royal-violet gradient across full 720x1600
        c.gradient(Rect::new(0, 0, W, 820), BG_TOP, BG_MID);
        c.gradient(Rect::new(0, 820, W, H), BG_MID, BG_BOT);

        // Subtle Hypernova synth-space holo grid
        let grid_line = mix(BG_MID, GRID_COL, 0.42);
        for gx in (0..W).step_by(90) {
            c.fill(Rect::new(gx, 0, gx + 1, H), grid_line);
        }
        for gy in (180..H).step_by(90) {
            c.fill(Rect::new(0, gy, W, gy + 1), grid_line);
        }

        // Neon ringed gas giant / planet on the upper horizon
        let px = if self.sector % 2 == 1 { 568.0 } else { 152.0 };
        let py = 360.0;
        let pr = 56.0;
        c.circle(px, py, pr + 14.0, mix(BG_MID, VIOLET, 0.14));
        c.circle(px, py, pr + 6.0, mix(BG_MID, CYAN, 0.18));
        c.circle(px, py, pr, rgb(18, 12, 42));
        // Sunlit neon-violet & cyan crescent bands
        let sdx = if self.sector % 2 == 1 { 11.0 } else { -11.0 };
        c.circle(px + sdx, py - 5.0, pr - 10.0, rgb(64, 34, 128));
        c.circle(px + sdx * 1.25, py - 14.0, 22.0, rgb(92, 54, 178));
        c.circle(px + sdx * 1.1, py + 12.0, 16.0, rgb(42, 118, 168));
        c.ring(px, py, pr, 2.0, mix(BG_MID, VIOLET, 0.55));
        c.arc(px, py, pr, 3.0, -1.0, 1.15, CYAN);
        // Diagonal planetary ring
        c.line(px - 86.0, py + 24.0, px + 86.0, py - 24.0, 3.0, mix(BG_MID, MAGENTA, 0.55));
        c.line(px - 74.0, py + 28.0, px + 74.0, py - 20.0, 1.5, mix(BG_MID, CYAN, 0.55));

        // Base static stars
        for s in &self.stars {
            c.circle(s.x as f32, s.y as f32, s.r, mix(BG_MID, s.tint, 0.68));
        }

        // Far parallax neon-violet ridge
        let far_fill = rgb(22, 12, 44);
        let far_edge = mix(BG_BOT, VIOLET, 0.42);
        for i in 0..(TERRAIN_SAMPLES - 1) {
            let x0 = (i * 4) as i32;
            let x1 = ((i + 1) * 4) as i32;
            let y0 = self.far_ridge[i] as i32;
            let y1 = self.far_ridge[i + 1] as i32;
            c.fill(Rect::new(x0, y0.min(y1), x1 + 1, H), far_fill);
            c.line(x0 as f32, y0 as f32, x1 as f32, y1 as f32, 2.0, far_edge);
        }

        // Foreground sculpted neon-obsidian canyon
        for i in 0..(TERRAIN_SAMPLES - 1) {
            let x0 = (i * 4) as f32;
            let x1 = ((i + 1) * 4) as f32;
            let y0 = self.terrain[i];
            let y1 = self.terrain[i + 1];
            let slope = (y1 - y0) / 4.0;
            let lit = ((-slope * 0.55) + 0.5).clamp(0.0, 1.0);

            let crust = mix(rgb(28, 18, 56), rgb(74, 46, 134), lit);
            let mid_rock = mix(rgb(18, 11, 38), rgb(40, 24, 76), lit * 0.6);
            let deep_rock = rgb(10, 6, 22);

            let top = y0.min(y1) as i32;
            let ix0 = x0 as i32;
            let ix1 = x1 as i32 + 1;
            c.fill(Rect::new(ix0, top, ix1, (top + 20).min(H)), crust);
            c.fill(Rect::new(ix0, (top + 20).min(H), ix1, (top + 78).min(H)), mid_rock);
            c.fill(Rect::new(ix0, (top + 78).min(H), ix1, H), deep_rock);

            // Glowing electric-violet / cyan rim light
            let rim = mix(VIOLET_DIM, CYAN, lit * 0.85);
            c.line(x0, y0, x1, y1, 2.8, rim);
        }

        // Glowing crater rings & subsurface rock texture filling the deep lunar bedrock
        let mut crng = Rng::new(0xC4A7_E200 ^ (self.sector as u64 * 37));
        for _ in 0..28 {
            let cx = crng.range(36.0, 684.0);
            let surf = sample_h(&self.terrain, cx);
            let cy = surf + crng.range(34.0, 240.0);
            if cy > (H - 28) as f32 {
                continue;
            }
            if cy < surf + 70.0 && self.pads.iter().any(|p| cx > p.x0 - 24.0 && cx < p.x1 + 24.0) {
                continue;
            }
            let r = crng.range(10.0, 28.0);
            c.circle(cx, cy, r, rgb(12, 8, 28));
            c.arc(cx, cy, r, 1.8, 2.3, 5.4, mix(VIOLET_DIM, VIOLET, 0.45));
        }

        // Landing pad hardware deck
        for p in &self.pads {
            let col = if p.mult >= 3 { GOLD } else { LIME };
            let py = p.y as i32;
            let px0 = p.x0 as i32;
            let px1 = p.x1 as i32;
            c.fill(Rect::new(px0 + 8, py + 8, px0 + 16, (py + 34).min(H)), rgb(48, 32, 88));
            c.fill(Rect::new(px1 - 16, py + 8, px1 - 8, (py + 34).min(H)), rgb(48, 32, 88));
            c.round_rect(Rect::new(px0, py - 2, px1, py + 11), 4.0, rgb(28, 18, 56));
            c.fill(Rect::new(px0 + 4, py - 1, px1 - 4, py + 4), col);
            c.fill(Rect::new(px0 - 2, py - 16, px0 + 4, py + 2), WHITE);
            c.fill(Rect::new(px1 - 4, py - 16, px1 + 2, py + 2), WHITE);
        }
    }

    fn start_new_run(&mut self) {
        self.score = 0;
        self.streak = 0;
        self.setup_sector(1);
        self.mode = Mode::Playing;
    }

    fn next_sector(&mut self) {
        let next = self.sector + 1;
        self.setup_sector(next);
        self.mode = Mode::Playing;
    }

    fn update_steer_from_touch(&mut self) {
        // Hybrid intuitive steering:
        // 1) Relative horizontal drag from where your finger touched down (like Hypernova thumb-glide!)
        // 2) Plus gentle pull toward touch_x if you tap directly to the left/right of the ship.
        let drag_dx = (self.touch_x - self.anchor_x) / 115.0;
        let rel_ship = (self.touch_x - self.x) / 220.0;
        let raw = if (self.touch_x - self.anchor_x).abs() > 14.0 {
            drag_dx
        } else {
            rel_ship * 0.65
        };
        self.steer = raw.clamp(-1.0, 1.0);
    }

    fn tick(&mut self, dt: f32) {
        self.time += dt;
        if self.shake > 0.0 {
            self.shake = (self.shake - dt * 28.0).max(0.0);
        }
        if self.flash > 0.0 {
            self.flash = (self.flash - dt * 2.6).max(0.0);
        }

        // Particles
        for p in &mut self.particles {
            p.life -= dt;
            p.x += p.vx * dt;
            p.y += p.vy * dt;
            if p.kind == 2 {
                p.vy += self.gravity * 0.25 * dt;
                p.vx *= 1.0 - (1.8 * dt).min(0.4);
            } else if p.kind == 3 {
                p.vy += self.gravity * 0.9 * dt;
            } else if p.kind == 4 {
                p.size += 240.0 * dt;
            }
        }
        self.particles.retain(|p| p.life > 0.0);

        if self.mode == Mode::Landed {
            self.gear_compress = (self.gear_compress - dt * 10.0).max(0.0);
            return;
        }
        if self.mode != Mode::Playing {
            return;
        }

        // Smooth direct-touch attitude target:
        // While touching: ship smoothly tilts toward `steer * 0.68 rad` (~39 deg) AND fires main engine!
        // When released: SAS gently auto-levels upright so landings feel buttery smooth!
        let target_angle = if self.touching {
            self.update_steer_from_touch();
            self.steer * 0.68
        } else {
            self.steer *= 1.0 - (8.0 * dt).min(0.9);
            0.0
        };

        let ang_err = target_angle - self.angle;
        let torque = ang_err * 16.0 - self.omega * 6.4;
        self.omega = (self.omega + torque * dt).clamp(-3.8, 3.8);
        self.angle = (self.angle + self.omega * dt).clamp(-0.78, 0.78);

        // Emit cold-gas RCS puffs when actively banking
        if self.touching && self.fuel > 0.0 && ang_err.abs() > 0.08 {
            let side = if ang_err > 0.0 { -1.0 } else { 1.0 };
            self.emit_rcs(side);
        }

        // Gravity + solar wind
        self.vy += self.gravity * dt;
        self.vx += self.wind * dt;

        // Main plasma descent engine when touching anywhere!
        let firing = self.touching && self.fuel > 0.0;
        if firing {
            let main_accel = self.gravity * 2.48;
            let (sn, cs) = self.angle.sin_cos();
            self.vx += sn * main_accel * dt;
            self.vy -= cs * main_accel * dt;
            self.fuel = (self.fuel - 8.6 * dt).max(0.0);
            self.emit_main_plume(sn, cs);
        }

        // Integrate position
        self.x += self.vx * dt;
        self.y += self.vy * dt;

        if self.x < 26.0 {
            self.x = 26.0;
            self.vx = self.vx.abs() * 0.25;
        } else if self.x > WF - 26.0 {
            self.x = WF - 26.0;
            self.vx = -self.vx.abs() * 0.25;
        }
        if self.y < (PLAY_TOP + 26) as f32 {
            self.y = (PLAY_TOP + 26) as f32;
            self.vy = self.vy.max(0.0);
        }

        // Floating fuel/score orbs
        for i in 0..self.orbs.len() {
            self.orbs[i].phase += dt * 3.2;
            if !self.orbs[i].taken {
                let dx = self.x - self.orbs[i].x;
                let dy = self.y - self.orbs[i].y;
                if dx * dx + dy * dy < 42.0 * 42.0 {
                    self.orbs[i].taken = true;
                    self.fuel = (self.fuel + 28.0).min(self.max_fuel);
                    self.score += 250;
                    let ox = self.orbs[i].x;
                    let oy = self.orbs[i].y;
                    push_p(
                        &mut self.particles,
                        Particle { x: ox, y: oy, vx: 0.0, vy: 0.0, life: 0.35, max_life: 0.35, size: 10.0, color: CYAN, kind: 4 },
                    );
                    for _ in 0..18 {
                        let a = self.rng.range(0.0, 2.0 * PI);
                        let sp = self.rng.range(45.0, 140.0);
                        let p = Particle {
                            x: ox,
                            y: oy,
                            vx: a.cos() * sp,
                            vy: a.sin() * sp,
                            life: 0.45,
                            max_life: 0.45,
                            size: 3.4,
                            color: if self.rng.f32() < 0.5 { CYAN } else { LIME },
                            kind: 1,
                        };
                        push_p(&mut self.particles, p);
                    }
                }
            }
        }

        // Ground-proximity regolith dust & neon sparks
        let foot_y = self.y + 30.0;
        let ground_y = sample_h(&self.terrain, self.x);
        let alt = ground_y - foot_y;
        if firing && alt > 0.0 && alt < 170.0 {
            let k = 1.0 - alt / 170.0;
            let count = if k > 0.5 { 3 } else { 1 };
            for _ in 0..count {
                let dir = if self.rng.f32() < 0.5 { -1.0 } else { 1.0 };
                let p = Particle {
                    x: self.x + self.rng.range(-18.0, 18.0),
                    y: ground_y - 2.0,
                    vx: dir * self.rng.range(60.0, 190.0) * (0.4 + k),
                    vy: -self.rng.range(14.0, 64.0) * k,
                    life: self.rng.range(0.32, 0.7),
                    max_life: 0.7,
                    size: self.rng.range(2.2, 4.6),
                    color: if self.rng.f32() < 0.35 { CYAN } else { VIOLET },
                    kind: 2,
                };
                push_p(&mut self.particles, p);
            }
        }

        // Terrain collision check
        let lf = sample_h(&self.terrain, self.x - 18.0);
        let rf = sample_h(&self.terrain, self.x + 18.0);
        let hit_y = lf.min(ground_y).min(rf);
        if foot_y >= hit_y {
            self.resolve_touchdown(hit_y);
        }
    }

    fn emit_main_plume(&mut self, sn: f32, cs: f32) {
        let nx = self.x - 20.0 * sn;
        let ny = self.y + 20.0 * cs;
        for _ in 0..3 {
            let a = self.angle + self.rng.range(-0.24, 0.24);
            let sp = self.rng.range(150.0, 260.0);
            let col = match self.rng.next_u32() % 4 {
                0 => WHITE,
                1 => CYAN,
                2 => VIOLET,
                _ => MAGENTA,
            };
            let p = Particle {
                x: nx + self.rng.range(-4.0, 4.0),
                y: ny + self.rng.range(-2.0, 2.0),
                vx: self.vx * 0.3 - a.sin() * sp,
                vy: self.vy * 0.3 + a.cos() * sp,
                life: self.rng.range(0.14, 0.28),
                max_life: 0.28,
                size: self.rng.range(3.2, 6.4),
                color: col,
                kind: 0,
            };
            push_p(&mut self.particles, p);
        }
    }

    fn emit_rcs(&mut self, side: f32) {
        let (sn, cs) = self.angle.sin_cos();
        let lx = side * 16.0;
        let ly = -12.0;
        let px = self.x + lx * cs - ly * sn;
        let py = self.y + lx * sn + ly * cs;
        let p = Particle {
            x: px,
            y: py,
            vx: self.vx + side * cs * 105.0 + self.rng.range(-10.0, 10.0),
            vy: self.vy + side * sn * 105.0 + self.rng.range(-10.0, 10.0),
            life: 0.14,
            max_life: 0.14,
            size: 2.5,
            color: CYAN,
            kind: 1,
        };
        push_p(&mut self.particles, p);
    }

    fn resolve_touchdown(&mut self, hit_y: f32) {
        self.y = hit_y - 30.0;
        let v_touch = self.vy;
        let h_touch = self.vx.abs();
        let tilt_deg = self.angle.abs() * 180.0 / PI;

        let on_pad = self
            .pads
            .iter()
            .copied()
            .find(|p| self.x - 16.0 >= p.x0 && self.x + 16.0 <= p.x1 && (hit_y - p.y).abs() < 8.0);

        let safe_v = 48.0;
        let safe_h = 28.0;
        let safe_tilt = 20.0;

        if let Some(pad) = on_pad {
            if v_touch <= safe_v && h_touch <= safe_h && tilt_deg <= safe_tilt {
                self.mode = Mode::Landed;
                self.touching = false;
                self.vx = 0.0;
                self.vy = 0.0;
                self.omega = 0.0;
                self.angle *= 0.2;
                self.gear_compress = 5.0;
                self.streak += 1;

                let center_err = (self.x - pad.cx()).abs() / (pad.width() * 0.5);
                let grade = if v_touch < 24.0 && h_touch < 12.0 && tilt_deg < 8.0 && center_err < 0.38 {
                    3
                } else if v_touch < 36.0 && h_touch < 20.0 && tilt_deg < 14.0 {
                    2
                } else {
                    1
                };

                let base_pts = 150 * pad.mult;
                let fuel_pts = (self.fuel * 3.0) as u32;
                let precision_pts = match grade {
                    3 => 300 * pad.mult,
                    2 => 120 * pad.mult,
                    _ => 40,
                } + (self.streak.saturating_sub(1) * 75);
                let total_pts = base_pts + fuel_pts + precision_pts;

                self.score += total_pts;
                if self.score > self.save.best {
                    self.save.best = self.score;
                }
                if self.sector + 1 > self.save.max_sector {
                    self.save.max_sector = self.sector + 1;
                }
                if grade == 3 {
                    self.save.perfects += 1;
                }
                self.save.save();

                self.summary = Some(LandingSummary {
                    grade,
                    pad_mult: pad.mult,
                    base_pts,
                    fuel_pts,
                    precision_pts,
                    total_pts,
                    v_touch,
                    h_touch,
                });

                push_p(
                    &mut self.particles,
                    Particle {
                        x: self.x,
                        y: hit_y - 4.0,
                        vx: 0.0,
                        vy: 0.0,
                        life: 0.45,
                        max_life: 0.45,
                        size: 14.0,
                        color: if grade == 3 { GOLD } else { LIME },
                        kind: 4,
                    },
                );
                for _ in 0..26 {
                    let dir = if self.rng.f32() < 0.5 { -1.0 } else { 1.0 };
                    let p = Particle {
                        x: self.x + self.rng.range(-24.0, 24.0),
                        y: hit_y - 2.0,
                        vx: dir * self.rng.range(40.0, 160.0),
                        vy: -self.rng.range(12.0, 62.0),
                        life: 0.65,
                        max_life: 0.65,
                        size: 3.5,
                        color: if grade == 3 { GOLD } else { CYAN },
                        kind: 2,
                    };
                    push_p(&mut self.particles, p);
                }
                println!("moonlander: landed sector={} pad={}x grade={} score={}", self.sector, pad.mult, grade, self.score);
                return;
            } else if v_touch > safe_v {
                self.crash_reason = "IMPACT TOO FAST  (KEEP V < 48)";
            } else if h_touch > safe_h {
                self.crash_reason = "DRIFT TOO FAST  (KEEP H < 28)";
            } else {
                self.crash_reason = "TILTED ON TOUCHDOWN  (LEVEL < 20°)";
            }
        } else {
            self.crash_reason = "MISSED LANDING PAD — UNEVEN ROCK";
        }

        // Hypernova-style neon shockwave explosion!
        self.mode = Mode::Crashed;
        self.touching = false;
        self.streak = 0;
        self.shake = 18.0;
        self.flash = 0.9;
        push_p(
            &mut self.particles,
            Particle { x: self.x, y: self.y + 6.0, vx: 0.0, vy: 0.0, life: 0.52, max_life: 0.52, size: 10.0, color: MAGENTA, kind: 4 },
        );
        push_p(
            &mut self.particles,
            Particle { x: self.x, y: self.y + 6.0, vx: 0.0, vy: 0.0, life: 0.36, max_life: 0.36, size: 6.0, color: GOLD, kind: 4 },
        );
        for i in 0..64 {
            let a = self.rng.range(-PI * 0.96, -0.04);
            let sp = self.rng.range(55.0, 285.0);
            let col = match i % 4 {
                0 => WHITE,
                1 => GOLD,
                2 => MAGENTA,
                _ => CRIMSON,
            };
            let p = Particle {
                x: self.x + self.rng.range(-12.0, 12.0),
                y: self.y + self.rng.range(-8.0, 14.0),
                vx: a.cos() * sp + self.vx * 0.3,
                vy: a.sin() * sp,
                life: self.rng.range(0.45, 1.15),
                max_life: 1.15,
                size: self.rng.range(2.6, 7.2),
                color: col,
                kind: 3,
            };
            push_p(&mut self.particles, p);
        }
        println!("moonlander: crashed sector={} reason={} score={}", self.sector, self.crash_reason, self.score);
    }
}

fn rot_pt(cx: f32, cy: f32, lx: f32, ly: f32, sn: f32, cs: f32) -> [f32; 2] {
    [cx + lx * cs - ly * sn, cy + lx * sn + ly * cs]
}

fn draw_lander(c: &mut Canvas, g: &Game, ox: f32, oy: f32) {
    let cx = g.x + ox;
    let cy = g.y + oy;
    let (sn, cs) = g.angle.sin_cos();
    let p = |lx: f32, ly: f32| rot_pt(cx, cy, lx, ly, sn, cs);
    let leg_dy = 30.0 - g.gear_compress;

    // 1. Plasma thruster cone (Hypernova cyan -> violet -> white-hot core!)
    if g.mode == Mode::Playing && g.touching && g.fuel > 0.0 {
        let flick = ((g.time * 54.0).sin() * 0.5 + 0.5) * 16.0;
        c.triangle([p(-12.0, 20.0), p(12.0, 20.0), p(0.0, 56.0 + flick)], MAGENTA);
        c.triangle([p(-8.0, 20.0), p(8.0, 20.0), p(0.0, 44.0 + flick * 0.7)], CYAN);
        c.triangle([p(-4.0, 20.0), p(4.0, 20.0), p(0.0, 32.0 + flick * 0.4)], WHITE);
    }

    // 2. Angular neon landing gear struts + gold footpads
    let l_hip = p(-14.0, 12.0);
    let r_hip = p(14.0, 12.0);
    let l_foot = p(-25.0, leg_dy);
    let r_foot = p(25.0, leg_dy);
    c.line(l_hip[0], l_hip[1], l_foot[0], l_foot[1], 3.4, VIOLET);
    c.line(r_hip[0], r_hip[1], r_foot[0], r_foot[1], 3.4, VIOLET);
    c.line(p(-11.0, 17.0)[0], p(-11.0, 17.0)[1], p(-20.0, 21.0)[0], p(-20.0, 21.0)[1], 2.2, CYAN);
    c.line(p(11.0, 17.0)[0], p(11.0, 17.0)[1], p(20.0, 21.0)[0], p(20.0, 21.0)[1], 2.2, CYAN);
    c.line(p(-31.0, leg_dy)[0], p(-31.0, leg_dy)[1], p(-19.0, leg_dy)[0], p(-19.0, leg_dy)[1], 4.2, GOLD);
    c.line(p(19.0, leg_dy)[0], p(19.0, leg_dy)[1], p(31.0, leg_dy)[0], p(31.0, leg_dy)[1], 4.2, GOLD);

    // 3. Engine nozzle
    c.triangle([p(-6.0, 14.0), p(6.0, 14.0), p(-9.0, 21.0)], rgb(62, 44, 108));
    c.triangle([p(6.0, 14.0), p(9.0, 21.0), p(-9.0, 21.0)], rgb(92, 66, 152));

    // 4. Gold-foil / violet-trimmed descent chassis
    let d_tl = p(-18.0, 2.0);
    let d_tr = p(18.0, 2.0);
    let d_bl = p(-15.0, 15.0);
    let d_br = p(15.0, 15.0);
    c.triangle([d_tl, p(0.0, 2.0), d_bl], rgb(156, 104, 28));
    c.triangle([p(0.0, 2.0), p(0.0, 15.0), d_bl], rgb(214, 158, 48));
    c.triangle([p(0.0, 2.0), d_tr, d_br], GOLD);
    c.triangle([p(0.0, 2.0), d_br, p(0.0, 15.0)], rgb(228, 174, 58));
    c.line(d_tl[0], d_tl[1], d_tr[0], d_tr[1], 2.2, WHITE);

    // 5. Sleek angular Hypernova ascent cabin
    let c_top = p(0.0, -24.0);
    let c_ml = p(-17.0, -7.0);
    let c_mr = p(17.0, -7.0);
    let c_bl = p(-14.0, 2.0);
    let c_br = p(14.0, 2.0);
    c.triangle([c_top, c_mr, c_ml], WHITE);
    c.triangle([c_ml, c_mr, c_bl], rgb(186, 178, 224));
    c.triangle([c_mr, c_br, c_bl], rgb(146, 134, 198));
    c.line(c_top[0], c_top[1], c_mr[0], c_mr[1], 2.4, CYAN);
    c.line(c_top[0], c_top[1], c_ml[0], c_ml[1], 2.0, VIOLET);

    // 6. Glowing cyan-core cockpit visor
    c.triangle([p(-7.5, -12.0), p(7.5, -12.0), p(0.0, -3.0)], rgb(16, 26, 60));
    c.triangle([p(-5.5, -11.0), p(5.5, -11.0), p(0.0, -5.0)], CYAN);

    // 7. Pulsing magenta nav beacon on nose
    let strobe = (g.time * 5.0).sin() > 0.3;
    let tip = p(0.0, -25.0);
    c.circle(tip[0], tip[1], if strobe { 3.5 } else { 2.0 }, if strobe { MAGENTA } else { VIOLET_DIM });
}

fn draw_trajectory(c: &mut Canvas, g: &Game) {
    if g.mode != Mode::Playing {
        return;
    }
    let mut sx = g.x;
    let mut sy = g.y + 30.0;
    let mut svx = g.vx;
    let mut svy = g.vy;
    let step = 0.13;
    for i in 0..24 {
        svx += g.wind * step;
        svy += g.gravity * step;
        sx += svx * step;
        sy += svy * step;
        if sx < 20.0 || sx > WF - 20.0 || sy >= sample_h(&g.terrain, sx) {
            let ty = sample_h(&g.terrain, sx);
            let on_pad = g.pads.iter().any(|p| sx >= p.x0 + 12.0 && sx <= p.x1 - 12.0);
            c.ring(sx, ty - 2.0, 8.0, 2.2, if on_pad { LIME } else { MAGENTA });
            break;
        }
        if i % 2 == 1 {
            let fade = 1.0 - (i as f32 / 26.0);
            c.circle(sx, sy, 2.2, mix(BG_MID, CYAN, fade * 0.72));
        }
    }
}

fn draw(c: &mut Canvas, f: &Fonts, g: &Game) {
    c.px.copy_from_slice(&g.bg.px);
    c.reset_clip();

    let (ox, oy) = if g.shake > 0.2 {
        ((g.time * 78.0).sin() * g.shake, (g.time * 64.0).cos() * g.shake * 0.7)
    } else {
        (0.0, 0.0)
    };

    // 1. Twinkling neon stars
    for (i, s) in g.stars.iter().enumerate() {
        if i % 3 == 0 {
            let tw = (g.time * 2.8 + s.phase).sin() * 0.5 + 0.5;
            if tw > 0.62 {
                c.circle(s.x as f32, s.y as f32, s.r + 0.7, s.tint);
            }
        }
    }

    // 2. Holographic landing pads + vertical guide beams
    let pulse = (g.time * 5.2).sin() * 0.5 + 0.5;
    for p in &g.pads {
        let is_bonus = p.mult >= 3;
        let col = if is_bonus { GOLD } else { LIME };
        let py = p.y;
        // Faint vertical holographic approach rails above pad
        let beam = mix(BG_BOT, col, 0.16 + 0.12 * pulse);
        c.line(p.x0 + 1.0, py - 16.0, p.x0 + 1.0, py - 120.0, 2.0, beam);
        c.line(p.x1 - 1.0, py - 16.0, p.x1 - 1.0, py - 120.0, 2.0, beam);
        // Glowing beacons
        let rg = 4.5 + pulse * 5.0;
        c.circle(p.x0 + 1.0, py - 17.0, rg, mix(BG_BOT, col, 0.35 * pulse + 0.22));
        c.circle(p.x0 + 1.0, py - 17.0, 3.2, col);
        c.circle(p.x1 - 1.0, py - 17.0, rg, mix(BG_BOT, col, 0.35 * pulse + 0.22));
        c.circle(p.x1 - 1.0, py - 17.0, 3.2, col);
        // Multiplier label
        let ly = (py as i32 + 34).min(H - 12);
        f.bold(20.0).centered(c, &format!("{}X PAD", p.mult), p.x0 as i32 - 24, p.x1 as i32 + 24, ly, col);
    }

    // 3. Floating glowing fuel orbs
    for orb in &g.orbs {
        if orb.taken {
            continue;
        }
        let by = orb.y + orb.phase.sin() * 8.0;
        c.ring(orb.x, by, 21.0 + (orb.phase * 1.4).sin() * 3.0, 2.2, mix(BG_MID, CYAN, 0.6));
        c.circle(orb.x, by, 13.0, mix(BG_MID, VIOLET, 0.65));
        c.circle(orb.x, by, 7.5, CYAN);
        f.bold(15.0).centered(c, "+FUEL", orb.x as i32 - 36, orb.x as i32 + 36, by as i32 + 34, CYAN);
    }

    // 4. Parabolic trajectory arc
    draw_trajectory(c, g);

    // 5. Direct-touch neon vector reticle (shows your thumb's thrust vector!)
    if g.mode == Mode::Playing && g.touching {
        let tx = g.touch_x;
        let ty = g.touch_y;
        c.ring(tx, ty, 32.0 + pulse * 6.0, 2.5, mix(BG_MID, CYAN, 0.65));
        c.ring(tx, ty, 14.0, 2.0, MAGENTA);
        // Subtle dashed tether toward ship
        c.line(g.x, g.y + 18.0, tx, ty, 1.5, mix(BG_MID, VIOLET, 0.4));
    }

    // 6. Ground proximity spotlight & dynamic shadow
    if g.mode != Mode::Crashed {
        let foot_y = g.y + 30.0;
        let gy = sample_h(&g.terrain, g.x);
        let alt = (gy - foot_y).max(0.0);
        if alt < 280.0 {
            let k = 1.0 - alt / 280.0;
            let spread = 20.0 + alt * 0.22;
            c.triangle(
                [[g.x + ox, g.y + 18.0 + oy], [g.x - spread + ox, gy + oy], [g.x + spread + ox, gy + oy]],
                mix(BG_BOT, CYAN, 0.12 * k),
            );
            let sw = (14.0 + k * 22.0) as i32;
            c.round_rect_alpha(
                Rect::new((g.x + ox) as i32 - sw, (gy + oy) as i32 - 3, (g.x + ox) as i32 + sw, (gy + oy) as i32 + 4),
                3.0,
                rgb(4, 2, 10),
                0.25 + k * 0.55,
            );
        }
    }

    // 7. Particles
    for pt in &g.particles {
        let frac = (pt.life / pt.max_life).clamp(0.0, 1.0);
        if pt.kind == 4 {
            c.ring(pt.x + ox, pt.y + oy, pt.size, 3.8 * frac + 1.0, mix(BG_MID, pt.color, frac));
        } else {
            let r = (pt.size * (0.4 + 0.6 * frac)).max(1.2);
            c.circle(pt.x + ox, pt.y + oy, r, mix(BG_MID, pt.color, frac));
        }
    }

    // 8. Lander
    if g.mode != Mode::Crashed {
        draw_lander(c, g, ox, oy);
    }

    // 9. Crash flash
    if g.flash > 0.02 {
        c.round_rect_alpha(Rect::new(0, 0, W, H), 0.0, MAGENTA, g.flash * 0.22);
    }

    // 10. Top notch-safe ears
    c.round_rect_alpha(HOME_BTN, 18.0, PANEL, 0.86);
    f.bold(22.0).centered(c, "< HOME", HOME_BTN.x0, HOME_BTN.x1, HOME_BTN.y0 + 30, WHITE);

    let right_lbl = match g.mode {
        Mode::Playing => "PAUSE",
        Mode::Paused => "RESUME",
        _ => "RETRY",
    };
    c.round_rect_alpha(PAUSE_BTN, 18.0, PANEL, 0.86);
    f.bold(22.0).centered(c, right_lbl, PAUSE_BTN.x0, PAUSE_BTN.x1, PAUSE_BTN.y0 + 30, CYAN);

    // 11. Sleek floating Hypernova telemetry strip (y = 94..194)
    let hud = Rect::new(20, 94, W - 20, 192);
    c.round_rect_alpha(hud, 20.0, PANEL, 0.86);
    c.fill(Rect::new(42, 94, W - 42, 96), VIOLET_DIM);

    let sname = SECTOR_NAMES[(g.sector.saturating_sub(1) as usize) % SECTOR_NAMES.len()];
    f.bold(19.0).draw(c, &format!("SECTOR {:02} · {}", g.sector, sname), 38, 120, VIOLET);
    f.bold(19.0).draw(c, &format!("SCORE {}  BEST {}", g.score, g.save.best), 430, 120, MUTED);

    let alt = (sample_h(&g.terrain, g.x) - (g.y + 30.0)).max(0.0) as i32;
    let v_spd = g.vy.abs();
    let h_spd = g.vx.abs();
    let tilt = (g.angle * 180.0 / PI).abs();

    let v_col = if v_spd < 24.0 { LIME } else if v_spd < 48.0 { GOLD } else { CRIMSON };
    let h_col = if h_spd < 14.0 { LIME } else if h_spd < 28.0 { GOLD } else { CRIMSON };
    let t_col = if tilt < 10.0 { LIME } else if tilt < 20.0 { GOLD } else { CRIMSON };

    f.bold(22.0).draw(c, &format!("ALT {:03}m", alt), 38, 152, WHITE);
    f.bold(22.0).draw(c, &format!("V {:02}", v_spd as i32), 184, 152, v_col);
    f.bold(22.0).draw(c, &format!("H {:02}", h_spd as i32), 274, 152, h_col);
    f.bold(22.0).draw(c, &format!("TILT {:02}°", tilt as i32), 362, 152, t_col);

    if g.wind.abs() > 0.5 {
        let arrow = if g.wind > 0.0 { ">>" } else { "<<" };
        f.bold(19.0).draw(c, &format!("WIND {} {}", arrow, g.wind.abs() as i32), 514, 152, GOLD);
    } else if g.streak > 1 {
        f.bold(19.0).draw(c, &format!("STREAK {}X", g.streak), 532, 152, GOLD);
    } else {
        f.bold(19.0).draw(c, &format!("G {:.1}", g.gravity / 10.0), 598, 152, MUTED);
    }

    let fuel_pct = (g.fuel / g.max_fuel).clamp(0.0, 1.0);
    let fuel_col = if fuel_pct < 0.22 {
        if (g.time * 9.0).sin() > 0.0 { CRIMSON } else { MAGENTA }
    } else if fuel_pct < 0.45 {
        GOLD
    } else {
        CYAN
    };
    f.bold(16.0).draw(c, "FUEL", 38, 179, MUTED);
    c.round_rect(Rect::new(96, 168, 616, 180), 6.0, rgb(32, 20, 62));
    let bw = (520.0 * fuel_pct) as i32;
    if bw > 6 {
        c.round_rect(Rect::new(96, 168, 96 + bw, 180), 6.0, fuel_col);
    }
    f.bold(17.0).draw(c, &format!("{:02}%", (fuel_pct * 100.0) as i32), 628, 180, fuel_col);

    // Subtle floating approach cue when low
    if g.mode == Mode::Playing && alt < 240 {
        let over_pad = g.pads.iter().any(|p| g.x >= p.x0 + 10.0 && g.x <= p.x1 - 10.0);
        let (msg, col) = if over_pad {
            if v_spd > 44.0 {
                ("HOLD SCREEN TO BRAKE", CRIMSON)
            } else if tilt > 18.0 {
                ("RELEASE TO AUTO-LEVEL", GOLD)
            } else {
                ("PAD LOCKED — CLEAR TO LAND", LIME)
            }
        } else {
            ("DRAG TOWARD GLOWING PAD", CYAN)
        };
        c.round_rect_alpha(Rect::new(150, 204, 570, 238), 14.0, PANEL, 0.80);
        f.bold(18.0).centered(c, msg, 150, 570, 227, col);
    }

    // 12. Hypernova-style modal overlays (Title / Landed / Crashed / Paused)
    if g.mode != Mode::Playing {
        let card = Rect::new(42, 540, W - 42, 1126);
        c.round_rect_alpha(card, 28.0, VIOLET_DIM, 0.72);
        c.round_rect_alpha(card.inset(2), 26.0, PANEL, 0.94);

        match g.mode {
            Mode::Title => {
                f.bold(22.0).centered(c, "ARTEMIS NEON DESCENT", 60, W - 60, 604, CYAN);
                f.bold(58.0).centered(c, "MOON LANDER", 60, W - 60, 682, WHITE);
                f.bold(24.0).centered(c, "HOLD ANYWHERE TO THRUST", 60, W - 60, 752, LIME);
                f.bold(23.0).centered(c, "DRAG LEFT / RIGHT TO STEER  ·  RELEASE TO LEVEL", 60, W - 60, 790, MUTED);
                c.round_rect(Rect::new(82, 830, W - 82, 938), 18.0, rgb(12, 8, 28));
                f.bold(20.0).centered(c, "SAFE LANDING:  V < 48   H < 28   TILT < 20°", 82, W - 82, 872, CYAN);
                f.bold(20.0).centered(
                    c,
                    &format!("BEST {}   ·   MAX SECTOR {}   ·   PERFECTS {}", g.save.best, g.save.max_sector, g.save.perfects),
                    82,
                    W - 82,
                    912,
                    GOLD,
                );
                violet::button(c, &f.bold(32.0), OVERLAY_BTN, "TAP TO LAUNCH", VIOLET, WHITE);
            }
            Mode::Landed => {
                if let Some(s) = g.summary {
                    let (badge, col) = match s.grade {
                        3 => ("PERFECT LANDING  ***", GOLD),
                        2 => ("CLEAN TOUCHDOWN  **", LIME),
                        _ => ("ROUGH TOUCHDOWN  *", CYAN),
                    };
                    f.bold(22.0).centered(c, &format!("SECTOR {:02} COMPLETE", g.sector), 60, W - 60, 600, MUTED);
                    f.bold(40.0).centered(c, badge, 60, W - 60, 662, col);
                    c.round_rect(Rect::new(82, 704, W - 82, 926), 18.0, rgb(12, 8, 28));
                    f.bold(23.0).draw(c, &format!("PAD BONUS ({}X)", s.pad_mult), 112, 748, WHITE);
                    f.bold(23.0).draw(c, &format!("+{}", s.base_pts), 520, 748, LIME);
                    f.bold(23.0).draw(c, "FUEL RESERVE", 112, 790, WHITE);
                    f.bold(23.0).draw(c, &format!("+{}", s.fuel_pts), 520, 790, CYAN);
                    f.bold(23.0).draw(c, "PRECISION & STREAK", 112, 832, WHITE);
                    f.bold(23.0).draw(c, &format!("+{}", s.precision_pts), 520, 832, GOLD);
                    c.fill(Rect::new(112, 854, W - 112, 856), VIOLET_DIM);
                    f.bold(26.0).draw(c, "SECTOR TOTAL", 112, 896, WHITE);
                    f.bold(26.0).draw(c, &format!("+{}", s.total_pts), 512, 896, GOLD);
                    f.bold(19.0).centered(c, &format!("TOUCHDOWN V {:.0}  ·  H {:.0}", s.v_touch, s.h_touch), 82, W - 82, 954, MUTED);
                }
                violet::button(c, &f.bold(30.0), OVERLAY_BTN, &format!("LAUNCH SECTOR {:02}", g.sector + 1), LIME, rgb(8, 12, 24));
            }
            Mode::Crashed => {
                f.bold(22.0).centered(c, &format!("SECTOR {:02} SIGNAL LOST", g.sector), 60, W - 60, 610, MAGENTA);
                f.bold(48.0).centered(c, "HULL BREACHED", 60, W - 60, 680, CRIMSON);
                c.round_rect(Rect::new(76, 732, W - 76, 842), 18.0, rgb(34, 12, 28));
                f.bold(22.0).centered(c, g.crash_reason, 84, W - 84, 794, GOLD);
                f.bold(25.0).centered(c, &format!("SCORE {}   ·   BEST {}", g.score, g.save.best), 60, W - 60, 910, WHITE);
                violet::button(c, &f.bold(32.0), OVERLAY_BTN, "TRY AGAIN", MAGENTA, WHITE);
            }
            Mode::Paused => {
                f.bold(22.0).centered(c, &format!("SECTOR {:02}", g.sector), 60, W - 60, 628, CYAN);
                f.bold(48.0).centered(c, "FLIGHT PAUSED", 60, W - 60, 700, WHITE);
                f.bold(24.0).centered(c, "Lander holding orbital vector.", 60, W - 60, 774, MUTED);
                f.bold(24.0).centered(c, &format!("SCORE {}   ·   BEST {}", g.score, g.save.best), 60, W - 60, 864, GOLD);
                violet::button(c, &f.bold(32.0), OVERLAY_BTN, "RESUME", VIOLET, WHITE);
            }
            Mode::Playing => {}
        }
    }
}

fn main() {
    let mut screen = Screen::open().expect("screen");
    let events = violet::events().expect("touch");
    let f = Fonts::load();
    let mut c = screen.canvas();

    let mut g = Game::new();
    let mut active = true;

    draw(&mut c, &f, &g);
    screen.show_all(&c);
    println!("moonlander: hypernova-edition v3 ready best={}", g.save.best);

    let mut last = Instant::now();
    loop {
        let animating = active
            && (g.mode == Mode::Playing
                || g.mode == Mode::Title
                || !g.particles.is_empty()
                || g.shake > 0.0
                || g.flash > 0.0);
        let timeout = Duration::from_millis(if animating { 16 } else { 250 });

        let mut got_event = false;
        match events.recv_timeout(timeout) {
            Ok(first) => {
                let mut ev = Some(first);
                while let Some(e) = ev {
                    got_event = true;
                    if e.focus_gained() {
                        active = true;
                        g.touching = false;
                        last = Instant::now();
                    }
                    if e.kind == LIFECYCLE && e.value == FOCUS_LOST {
                        g.touching = false;
                        if g.mode == Mode::Playing {
                            g.mode = Mode::Paused;
                        }
                        active = false;
                    }
                    if e.kind == TOUCH_DOWN {
                        if HOME_BTN.contains(e.x, e.y) {
                            g.touching = false;
                            if g.mode == Mode::Playing {
                                g.mode = Mode::Paused;
                            }
                            active = false;
                            violet::home();
                        } else if PAUSE_BTN.contains(e.x, e.y) {
                            match g.mode {
                                Mode::Playing => {
                                    g.mode = Mode::Paused;
                                    g.touching = false;
                                }
                                Mode::Paused => {
                                    g.mode = Mode::Playing;
                                    last = Instant::now();
                                }
                                _ => {
                                    g.start_new_run();
                                    last = Instant::now();
                                }
                            }
                        } else if g.mode != Mode::Playing {
                            // Tap anywhere on the button (or screen on Title) to start/continue!
                            if OVERLAY_BTN.contains(e.x, e.y) || g.mode == Mode::Title {
                                match g.mode {
                                    Mode::Title => g.mode = Mode::Playing,
                                    Mode::Landed => g.next_sector(),
                                    Mode::Crashed => g.start_new_run(),
                                    Mode::Paused => g.mode = Mode::Playing,
                                    Mode::Playing => {}
                                }
                                last = Instant::now();
                            }
                        } else if e.y > PLAY_TOP {
                            // Direct-touch thrust + vector steering anywhere on screen!
                            g.touching = true;
                            g.anchor_x = e.x as f32;
                            g.touch_x = e.x as f32;
                            g.touch_y = e.y as f32;
                            g.update_steer_from_touch();
                        }
                    } else if e.kind == TOUCH_MOVE && g.mode == Mode::Playing && g.touching {
                        g.touch_x = e.x as f32;
                        g.touch_y = e.y as f32;
                        g.update_steer_from_touch();
                    } else if e.kind == TOUCH_UP {
                        g.touching = false;
                    }
                    ev = events.try_recv().ok();
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
            Err(_) => {}
        }

        let now = Instant::now();
        let dt = (now - last).as_secs_f32().clamp(0.001, 0.05);
        last = now;

        if active && (animating || got_event) {
            g.tick(dt);
            draw(&mut c, &f, &g);
            screen.show_all(&c);
        }
    }
}
