//! HYPERNOVA — Neon-Violet Bullet-Hell Arcade Space Shooter for VioletOS.
//!
//! What it says before a flight, in a pause and after it is the phone's own box (violet::faceplate::kit `game`), and so is the key that leads to the pause.
use std::f32::consts::TAU;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use violet::{
    device::{FOCUS_LOST, LIFECYCLE, TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP},
    faceplate::{self as fp, kit::game::{self, Card, Shown}, touch::Pressed, Typography},
    rgb, Canvas, Color, Fonts, Rect, Screen, H, W,
};

const WF: f32 = W as f32;
const HF: f32 = H as f32;
const TOP_SAFE: f32 = 160.0;
/// The key that leads to the pause: a round one of the phone's (points).
const PAUSE_KEY: [f32; 2] = [12.0, 44.0];
const NOVA_BTN: Rect = Rect::new(530, 1430, 692, 1568);

// Palette — deep obsidian space with electric violet, cyan, magenta, gold.
const BG_TOP: Color = rgb(7, 6, 18);
const BG_BOT: Color = rgb(18, 9, 34);
const GRID_COL: Color = rgb(36, 18, 66);
const VIOLET: Color = rgb(174, 92, 255);
const VIOLET_DIM: Color = rgb(92, 42, 160);
const CYAN: Color = rgb(64, 240, 255);
const MAGENTA: Color = rgb(255, 64, 176);
const GOLD: Color = rgb(255, 212, 72);
const CRIMSON: Color = rgb(255, 68, 92);
const LIME: Color = rgb(104, 255, 148);
const WHITE: Color = rgb(246, 244, 255);
const MUTED: Color = rgb(148, 138, 178);
const PANEL: Color = rgb(24, 16, 44);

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

struct Star {
    x: f32,
    y: f32,
    speed: f32,
    size: f32,
    layer: u8,
}

struct Bullet {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    dmg: i32,
    color: Color,
    radius: f32,
}

struct EnemyBullet {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    radius: f32,
    color: Color,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EnemyKind {
    Dart,
    Spinner,
    Cruiser,
    Sniper,
    Swarmer,
    Boss,
}

struct Enemy {
    kind: EnemyKind,
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    hp: i32,
    max_hp: i32,
    radius: f32,
    age: f32,
    fire_cd: f32,
    hit_flash: f32,
    phase: f32,
}

#[derive(Clone, Copy)]
enum PowerKind {
    Weapon,
    Shield,
    Nova,
    Gem,
}

struct PowerUp {
    kind: PowerKind,
    x: f32,
    y: f32,
    vy: f32,
    age: f32,
}

struct Particle {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    life: f32,
    max_life: f32,
    size: f32,
    color: Color,
}

struct Shockwave {
    x: f32,
    y: f32,
    r: f32,
    max_r: f32,
    color: Color,
    width: f32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Title,
    Playing,
    Paused,
    GameOver,
}

fn points(n: u64) -> String {
    if n < 1000 { n.to_string() } else { format!("{},{:03}", n / 1000, n % 1000) }
}

struct Sfx;
impl Sfx {
    fn new() -> Self {
        Self
    }
    fn play(&mut self, _hz: u32, _ms: u32, _min_gap_ms: u64) {}
}

struct Game {
    mode: Mode,
    rng: Rng,
    time: f32,
    score: u64,
    best: u64,
    new_best: bool,
    wave: u32,
    wave_timer: f32,
    boss_active: bool,
    combo: u32,
    combo_timer: f32,

    // Player
    px: f32,
    py: f32,
    target_x: f32,
    target_y: f32,
    touching: bool,
    hp: i32,
    max_hp: i32,
    shield: bool,
    invuln: f32,
    weapon_lvl: u32,
    fire_cd: f32,
    nova: f32, // 0..100

    // World
    shake: f32,
    grid_y: f32,
    spawn_cd: f32,
    stars: Vec<Star>,
    bullets: Vec<Bullet>,
    ebullets: Vec<EnemyBullet>,
    enemies: Vec<Enemy>,
    powerups: Vec<PowerUp>,
    particles: Vec<Particle>,
    waves: Vec<Shockwave>,
    sfx: Sfx,

    /// What it says over the picture, and the key of the pause under a finger.
    shown: Shown,
    pause: Pressed,
}

fn load_best() -> u64 {
    std::fs::read_to_string("/data/hypernova")
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
        .unwrap_or(0)
}

fn save_best(best: u64) {
    let _ = std::fs::write("/data/hypernova", format!("{best}\n"));
}

impl Game {
    fn new() -> Self {
        let mut rng = Rng::new(0x9e37_79b9_7f4a_7c15);
        let mut stars = Vec::with_capacity(72);
        for i in 0..72 {
            let layer = (i % 3) as u8;
            let speed = match layer {
                0 => 65.0,
                1 => 145.0,
                _ => 270.0,
            };
            let size = match layer {
                0 => 1.8,
                1 => 2.6,
                _ => 3.5,
            };
            stars.push(Star {
                x: rng.range(0.0, WF),
                y: rng.range(0.0, HF),
                speed,
                size,
                layer,
            });
        }
        Self {
            mode: Mode::Title,
            rng,
            time: 0.0,
            score: 0,
            best: load_best(),
            new_best: false,
            wave: 1,
            wave_timer: 0.0,
            boss_active: false,
            combo: 1,
            combo_timer: 0.0,
            px: WF * 0.5,
            py: 1220.0,
            target_x: WF * 0.5,
            target_y: 1220.0,
            touching: false,
            hp: 5,
            max_hp: 5,
            shield: true,
            invuln: 0.0,
            weapon_lvl: 1,
            fire_cd: 0.0,
            nova: 40.0,
            shake: 0.0,
            grid_y: 0.0,
            spawn_cd: 0.6,
            stars,
            bullets: Vec::with_capacity(96),
            ebullets: Vec::with_capacity(128),
            enemies: Vec::with_capacity(32),
            powerups: Vec::with_capacity(16),
            particles: Vec::with_capacity(160),
            waves: Vec::with_capacity(12),
            sfx: Sfx::new(),
            shown: Shown::default(),
            pause: Pressed::default(),
        }
    }

    fn start_run(&mut self) {
        self.mode = Mode::Playing;
        self.score = 0;
        self.new_best = false;
        self.wave = 1;
        self.wave_timer = 0.0;
        self.boss_active = false;
        self.combo = 1;
        self.combo_timer = 0.0;
        self.px = WF * 0.5;
        self.py = 1220.0;
        self.target_x = WF * 0.5;
        self.target_y = 1220.0;
        self.touching = false;
        self.hp = 5;
        self.max_hp = 5;
        self.shield = true;
        self.invuln = 1.5;
        self.weapon_lvl = 1;
        self.fire_cd = 0.0;
        self.nova = 50.0;
        self.shake = 0.0;
        self.spawn_cd = 0.5;
        self.bullets.clear();
        self.ebullets.clear();
        self.enemies.clear();
        self.powerups.clear();
        self.particles.clear();
        self.waves.clear();
        self.spawn_shockwave(self.px, self.py, 260.0, CYAN, 7.0);
        self.sfx.play(660, 120, 0);
    }

    fn spawn_particles(&mut self, x: f32, y: f32, n: usize, color: Color, speed: f32) {
        for _ in 0..n {
            if self.particles.len() >= 180 {
                self.particles.remove(0);
            }
            let ang = self.rng.range(0.0, TAU);
            let spd = self.rng.range(speed * 0.25, speed);
            let life = self.rng.range(0.22, 0.58);
            self.particles.push(Particle {
                x,
                y,
                vx: ang.cos() * spd,
                vy: ang.sin() * spd,
                life,
                max_life: life,
                size: self.rng.range(3.0, 9.0),
                color,
            });
        }
    }

    fn spawn_shockwave(&mut self, x: f32, y: f32, max_r: f32, color: Color, width: f32) {
        if self.waves.len() >= 14 {
            self.waves.remove(0);
        }
        self.waves.push(Shockwave { x, y, r: 16.0, max_r, color, width });
    }

    fn trigger_nova(&mut self) {
        if self.nova < 100.0 || self.mode != Mode::Playing {
            return;
        }
        self.nova = 0.0;
        self.shake = 22.0;
        self.invuln = self.invuln.max(1.2);
        self.spawn_shockwave(self.px, self.py, 1100.0, MAGENTA, 14.0);
        self.spawn_shockwave(self.px, self.py, 820.0, CYAN, 9.0);
        self.spawn_particles(self.px, self.py, 42, MAGENTA, 520.0);
        self.sfx.play(180, 260, 0);

        // Vaporize all enemy bullets into score sparks!
        let cleared = self.ebullets.len() as u64;
        let drained: Vec<_> = self.ebullets.drain(..).collect();
        for b in drained {
            self.spawn_particles(b.x, b.y, 2, CYAN, 160.0);
        }
        self.add_score(cleared * 25);

        // Massive damage to all enemies on screen
        for e in &mut self.enemies {
            e.hp -= 18 + (self.wave as i32) * 3;
            e.hit_flash = 0.22;
        }
    }

    fn add_score(&mut self, pts: u64) {
        self.score = self.score.saturating_add(pts * self.combo as u64);
        if self.score > self.best {
            self.best = self.score;
            self.new_best = true;
        }
    }

    fn bump_combo(&mut self) {
        self.combo = (self.combo + 1).min(16);
        self.combo_timer = 4.2;
    }

    fn fire_player(&mut self) {
        let lvl = self.weapon_lvl;
        let spd = -1180.0;
        match lvl {
            1 => {
                self.bullets.push(Bullet { x: self.px - 18.0, y: self.py - 32.0, vx: 0.0, vy: spd, dmg: 2, color: CYAN, radius: 6.0 });
                self.bullets.push(Bullet { x: self.px + 18.0, y: self.py - 32.0, vx: 0.0, vy: spd, dmg: 2, color: CYAN, radius: 6.0 });
            }
            2 => {
                self.bullets.push(Bullet { x: self.px, y: self.py - 42.0, vx: 0.0, vy: spd * 1.08, dmg: 3, color: WHITE, radius: 7.0 });
                self.bullets.push(Bullet { x: self.px - 26.0, y: self.py - 22.0, vx: -130.0, vy: spd, dmg: 2, color: CYAN, radius: 6.0 });
                self.bullets.push(Bullet { x: self.px + 26.0, y: self.py - 22.0, vx: 130.0, vy: spd, dmg: 2, color: CYAN, radius: 6.0 });
            }
            3 => {
                for &(dx, vx, col, dmg) in &[
                    (0.0, 0.0, VIOLET, 3),
                    (-22.0, -90.0, CYAN, 2),
                    (22.0, 90.0, CYAN, 2),
                    (-36.0, -240.0, MAGENTA, 2),
                    (36.0, 240.0, MAGENTA, 2),
                ] {
                    self.bullets.push(Bullet { x: self.px + dx, y: self.py - 30.0, vx, vy: spd, dmg, color: col, radius: 6.5 });
                }
            }
            _ => {
                // Level 4: HYPER-PLASMA FAN
                for &(dx, vx, col, dmg, r) in &[
                    (-14.0, 0.0, WHITE, 3, 7.5),
                    (14.0, 0.0, WHITE, 3, 7.5),
                    (-30.0, -140.0, CYAN, 2, 6.5),
                    (30.0, 140.0, CYAN, 2, 6.5),
                    (-42.0, -300.0, MAGENTA, 2, 6.0),
                    (42.0, 300.0, MAGENTA, 2, 6.0),
                ] {
                    self.bullets.push(Bullet { x: self.px + dx, y: self.py - 32.0, vx, vy: spd * 1.06, dmg, color: col, radius: r });
                }
            }
        }
        self.sfx.play(820 + lvl * 90, 22, 130);
    }

    fn spawn_wave_enemy(&mut self) {
        if self.boss_active {
            return;
        }
        let w = self.wave as i32;
        let roll = self.rng.f32();
        if roll < 0.28 {
            // V-formation of Darts
            let cx = self.rng.range(130.0, WF - 130.0);
            for k in -1..=1 {
                self.enemies.push(Enemy {
                    kind: EnemyKind::Dart,
                    x: cx + k as f32 * 76.0,
                    y: -50.0 - (k as f32).abs() * 55.0,
                    vx: k as f32 * 24.0,
                    vy: 290.0 + w as f32 * 18.0,
                    hp: 4 + w,
                    max_hp: 4 + w,
                    radius: 28.0,
                    age: 0.0,
                    fire_cd: 0.8 + self.rng.range(0.0, 0.6),
                    hit_flash: 0.0,
                    phase: 0.0,
                });
            }
        } else if roll < 0.50 {
            // Spinner drone
            self.enemies.push(Enemy {
                kind: EnemyKind::Spinner,
                x: self.rng.range(90.0, WF - 90.0),
                y: -60.0,
                vx: self.rng.range(-70.0, 70.0),
                vy: 145.0 + w as f32 * 8.0,
                hp: 10 + w * 2,
                max_hp: 10 + w * 2,
                radius: 36.0,
                age: 0.0,
                fire_cd: 0.7,
                hit_flash: 0.0,
                phase: self.rng.range(0.0, TAU),
            });
        } else if roll < 0.70 {
            // Sine Swarmer pack
            let cx = self.rng.range(160.0, WF - 160.0);
            for k in 0..3 {
                self.enemies.push(Enemy {
                    kind: EnemyKind::Swarmer,
                    x: cx,
                    y: -50.0 - k as f32 * 75.0,
                    vx: cx, // store center X in vx
                    vy: 215.0 + w as f32 * 12.0,
                    hp: 5 + w,
                    max_hp: 5 + w,
                    radius: 26.0,
                    age: k as f32 * 0.4,
                    fire_cd: 1.4,
                    hit_flash: 0.0,
                    phase: self.rng.range(0.0, TAU),
                });
            }
        } else if roll < 0.86 {
            // Laser Sniper
            self.enemies.push(Enemy {
                kind: EnemyKind::Sniper,
                x: self.rng.range(90.0, WF - 90.0),
                y: -60.0,
                vx: 0.0,
                vy: 170.0,
                hp: 8 + w * 2,
                max_hp: 8 + w * 2,
                radius: 30.0,
                age: 0.0,
                fire_cd: 1.35,
                hit_flash: 0.0,
                phase: 0.0,
            });
        } else {
            // Heavy Cruiser (drops power-up!)
            self.enemies.push(Enemy {
                kind: EnemyKind::Cruiser,
                x: self.rng.range(110.0, WF - 110.0),
                y: -80.0,
                vx: self.rng.range(-40.0, 40.0),
                vy: 105.0,
                hp: 22 + w * 5,
                max_hp: 22 + w * 5,
                radius: 48.0,
                age: 0.0,
                fire_cd: 1.1,
                hit_flash: 0.0,
                phase: 0.0,
            });
        }
    }

    fn spawn_boss(&mut self) {
        self.boss_active = true;
        let hp = 140 + (self.wave as i32) * 55;
        self.enemies.push(Enemy {
            kind: EnemyKind::Boss,
            x: WF * 0.5,
            y: -120.0,
            vx: 110.0,
            vy: 90.0,
            hp,
            max_hp: hp,
            radius: 92.0,
            age: 0.0,
            fire_cd: 1.2,
            hit_flash: 0.0,
            phase: 0.0,
        });
        self.spawn_shockwave(WF * 0.5, 280.0, 460.0, CRIMSON, 10.0);
        self.sfx.play(160, 260, 0);
    }

    fn maybe_drop_powerup(&mut self, x: f32, y: f32, kind: EnemyKind) {
        let chance = match kind {
            EnemyKind::Boss => 1.0,
            EnemyKind::Cruiser => 0.85,
            EnemyKind::Spinner | EnemyKind::Sniper => 0.35,
            _ => 0.14,
        };
        if self.rng.f32() > chance {
            return;
        }
        let r = self.rng.f32();
        let pk = if r < 0.28 {
            PowerKind::Weapon
        } else if r < 0.48 {
            PowerKind::Shield
        } else if r < 0.72 {
            PowerKind::Nova
        } else {
            PowerKind::Gem
        };
        self.powerups.push(PowerUp { kind: pk, x, y, vy: 155.0, age: 0.0 });
    }

    fn damage_player(&mut self) {
        if self.invuln > 0.0 {
            return;
        }
        if self.shield {
            self.shield = false;
            self.invuln = 1.4;
            self.shake = 16.0;
            self.spawn_shockwave(self.px, self.py, 360.0, CYAN, 10.0);
            self.spawn_particles(self.px, self.py, 26, CYAN, 360.0);
            self.ebullets.retain(|b| (b.x - self.px).hypot(b.y - self.py) > 280.0);
            self.sfx.play(300, 140, 0);
            return;
        }
        self.hp -= 1;
        self.combo = 1;
        self.weapon_lvl = self.weapon_lvl.saturating_sub(1).max(1);
        self.invuln = 1.8;
        self.shake = 22.0;
        self.spawn_shockwave(self.px, self.py, 320.0, CRIMSON, 10.0);
        self.spawn_particles(self.px, self.py, 34, CRIMSON, 420.0);
        self.ebullets.retain(|b| (b.x - self.px).hypot(b.y - self.py) > 260.0);
        self.sfx.play(140, 220, 0);
        if self.hp <= 0 {
            self.mode = Mode::GameOver;
            save_best(self.best);
        }
    }

    /// What it says over the picture, by what it is doing.
    fn card(&self) -> Option<Card> {
        let wave = |n: u32| format!("wave {n}");
        Some(match self.mode {
            Mode::Playing => return None,
            Mode::Title => Card {
                name: "Hypernova".into(),
                figure: (self.best > 0).then(|| (points(self.best), "your best".into())),
                says: "Slide to fly, the ship fires by itself. Touch Nova when it is full, and the sky is clear.",
                key: "Start".into(),
                ..Card::default()
            },
            Mode::Paused => Card { name: "Paused".into(), figure: Some((points(self.score), format!("points, {}", wave(self.wave)))), key: "Go on".into(), ..Card::default() },
            Mode::GameOver => Card {
                name: "The ship is lost".into(),
                figure: Some((points(self.score), if self.new_best { format!("points, more than ever, {}", wave(self.wave)) } else { format!("points, {}, your best is {}", wave(self.wave), points(self.best)) })),
                key: "Again".into(),
                ..Card::default()
            },
        })
    }

    fn update(&mut self, dt: f32) {
        let says = self.card();
        self.shown.step(says, dt);
        // (everything stands still in a pause)
        if self.mode == Mode::Paused {
            return;
        }
        let dt = dt.min(0.05);
        self.time += dt;
        self.grid_y = (self.grid_y + dt * 190.0) % 90.0;
        self.shake = (self.shake - dt * 52.0).max(0.0);

        for s in &mut self.stars {
            s.y += s.speed * dt;
            if s.y > HF + 6.0 {
                s.y = -6.0;
                s.x = self.rng.range(0.0, WF);
            }
        }

        // Particles & shockwaves always animate
        for p in &mut self.particles {
            p.x += p.vx * dt;
            p.y += p.vy * dt;
            p.vx *= 0.96;
            p.vy *= 0.96;
            p.life -= dt;
        }
        self.particles.retain(|p| p.life > 0.0);
        for w in &mut self.waves {
            w.r += (w.max_r - w.r) * (dt * 7.5).min(1.0) + dt * 260.0;
        }
        self.waves.retain(|w| w.r < w.max_r);

        if self.mode != Mode::Playing {
            self.px = WF * 0.5 + (self.time * 1.4).sin() * 90.0;
            self.py = 960.0 + (self.time * 2.2).cos() * 20.0;
            return;
        }

        // Smooth ship tracking
        let follow = (dt * 18.0).min(1.0);
        self.px += (self.target_x - self.px) * follow;
        self.py += (self.target_y - self.py) * follow;
        self.px = self.px.clamp(42.0, WF - 42.0);
        self.py = self.py.clamp(TOP_SAFE + 80.0, HF - 110.0);

        if self.invuln > 0.0 {
            self.invuln = (self.invuln - dt).max(0.0);
        }
        if self.combo_timer > 0.0 {
            self.combo_timer -= dt;
            if self.combo_timer <= 0.0 {
                self.combo = 1;
            }
        }
        self.nova = (self.nova + dt * 3.5).min(100.0);

        // Auto-fire while touching (or always fire at steady cadence so 1-tap works too)
        self.fire_cd -= dt;
        if self.touching && self.fire_cd <= 0.0 {
            self.fire_cd = if self.weapon_lvl >= 4 { 0.105 } else { 0.125 };
            self.fire_player();
        }

        // Wave progression & boss trigger
        if !self.boss_active {
            self.wave_timer += dt;
            self.spawn_cd -= dt;
            if self.spawn_cd <= 0.0 {
                self.spawn_wave_enemy();
                self.spawn_cd = (1.35 - (self.wave as f32 * 0.08)).max(0.55);
            }
            if self.wave_timer >= 26.0 {
                self.wave_timer = 0.0;
                self.spawn_boss();
            }
        }

        // Player bullets
        for b in &mut self.bullets {
            b.x += b.vx * dt;
            b.y += b.vy * dt;
        }
        self.bullets.retain(|b| b.y > -40.0 && b.x > -40.0 && b.x < WF + 40.0);

        // Enemy bullets
        for b in &mut self.ebullets {
            b.x += b.vx * dt;
            b.y += b.vy * dt;
        }
        self.ebullets.retain(|b| b.y > -40.0 && b.y < HF + 40.0 && b.x > -40.0 && b.x < WF + 40.0);

        // Update enemies & firing
        let mut new_ebullets = Vec::new();
        for e in &mut self.enemies {
            e.age += dt;
            e.hit_flash = (e.hit_flash - dt).max(0.0);
            match e.kind {
                EnemyKind::Dart => {
                    e.x += e.vx * dt;
                    e.y += e.vy * dt;
                    e.fire_cd -= dt;
                    if e.fire_cd <= 0.0 && e.y > 140.0 && e.y < 1000.0 {
                        e.fire_cd = 1.5;
                        let dx = self.px - e.x;
                        let dy = self.py - e.y;
                        let d = dx.hypot(dy).max(1.0);
                        new_ebullets.push(EnemyBullet {
                            x: e.x,
                            y: e.y + 18.0,
                            vx: dx / d * 410.0,
                            vy: dy / d * 410.0,
                            radius: 8.0,
                            color: GOLD,
                        });
                    }
                }
                EnemyKind::Spinner => {
                    e.x += e.vx * dt;
                    e.y += e.vy * dt;
                    if e.x < 60.0 || e.x > WF - 60.0 {
                        e.vx = -e.vx;
                    }
                    e.phase += dt * 3.2;
                    e.fire_cd -= dt;
                    if e.fire_cd <= 0.0 && e.y > 120.0 && e.y < 1100.0 {
                        e.fire_cd = 1.25;
                        for k in 0..6 {
                            let a = e.phase + (k as f32) * (TAU / 6.0);
                            new_ebullets.push(EnemyBullet {
                                x: e.x,
                                y: e.y,
                                vx: a.cos() * 290.0,
                                vy: a.sin() * 290.0,
                                radius: 8.5,
                                color: GOLD,
                            });
                        }
                    }
                }
                EnemyKind::Swarmer => {
                    e.y += e.vy * dt;
                    e.x = (e.vx + (e.age * 4.2 + e.phase).sin() * 145.0).clamp(44.0, WF - 44.0);
                }
                EnemyKind::Sniper => {
                    if e.y < 320.0 {
                        e.y += e.vy * dt;
                    } else {
                        e.y += 28.0 * dt;
                    }
                    e.fire_cd -= dt;
                    if e.fire_cd <= 0.0 && e.y > 140.0 && e.y < 1100.0 {
                        e.fire_cd = 1.85;
                        let dx = self.px - e.x;
                        let dy = self.py - e.y;
                        let d = dx.hypot(dy).max(1.0);
                        for spd in [520.0, 620.0] {
                            new_ebullets.push(EnemyBullet {
                                x: e.x,
                                y: e.y + 20.0,
                                vx: dx / d * spd,
                                vy: dy / d * spd,
                                radius: 8.0,
                                color: MAGENTA,
                            });
                        }
                    }
                }
                EnemyKind::Cruiser => {
                    e.x += e.vx * dt;
                    e.y += e.vy * dt;
                    if e.x < 70.0 || e.x > WF - 70.0 {
                        e.vx = -e.vx;
                    }
                    e.fire_cd -= dt;
                    if e.fire_cd <= 0.0 && e.y > 120.0 && e.y < 1100.0 {
                        e.fire_cd = 1.35;
                        for spread in [-0.35f32, -0.17, 0.0, 0.17, 0.35] {
                            new_ebullets.push(EnemyBullet {
                                x: e.x,
                                y: e.y + 30.0,
                                vx: spread.sin() * 340.0,
                                vy: spread.cos() * 340.0,
                                radius: 9.0,
                                color: CRIMSON,
                            });
                        }
                    }
                }
                EnemyKind::Boss => {
                    if e.y < 300.0 {
                        e.y += e.vy * dt;
                    } else {
                        e.x += e.vx * dt;
                        if e.x < 130.0 || e.x > WF - 130.0 {
                            e.vx = -e.vx;
                        }
                    }
                    let enraged = e.hp < e.max_hp / 2;
                    e.phase += dt * if enraged { 2.8 } else { 1.8 };
                    e.fire_cd -= dt;
                    if e.fire_cd <= 0.0 && e.y >= 260.0 {
                        e.fire_cd = if enraged { 0.58 } else { 0.82 };
                        let n = if enraged { 12 } else { 8 };
                        for k in 0..n {
                            let a = e.phase + (k as f32) * (TAU / n as f32);
                            new_ebullets.push(EnemyBullet {
                                x: e.x,
                                y: e.y + 20.0,
                                vx: a.cos() * 300.0,
                                vy: a.sin() * 300.0,
                                radius: 9.5,
                                color: if enraged { MAGENTA } else { CRIMSON },
                            });
                        }
                        // Twin aimed turret shots
                        for tx in [e.x - 68.0, e.x + 68.0] {
                            let dx = self.px - tx;
                            let dy = self.py - (e.y + 34.0);
                            let d = dx.hypot(dy).max(1.0);
                            new_ebullets.push(EnemyBullet {
                                x: tx,
                                y: e.y + 34.0,
                                vx: dx / d * 430.0,
                                vy: dy / d * 430.0,
                                radius: 9.0,
                                color: GOLD,
                            });
                        }
                    }
                }
            }
        }
        self.ebullets.extend(new_ebullets);

        // Player bullets vs enemies
        let mut bullet_alive = vec![true; self.bullets.len()];
        for (bi, b) in self.bullets.iter().enumerate() {
            for e in &mut self.enemies {
                if e.hp <= 0 {
                    continue;
                }
                if (b.x - e.x).hypot(b.y - e.y) < e.radius + b.radius {
                    e.hp -= b.dmg;
                    e.hit_flash = 0.09;
                    bullet_alive[bi] = false;
                    break;
                }
            }
        }
        let mut bi = 0;
        self.bullets.retain(|_| {
            let keep = bullet_alive[bi];
            bi += 1;
            keep
        });

        // Process defeated enemies
        let mut kills: Vec<(f32, f32, EnemyKind)> = Vec::new();
        self.enemies.retain(|e| {
            if e.hp <= 0 {
                kills.push((e.x, e.y, e.kind));
                return false;
            }
            e.y < HF + 120.0
        });
        for (x, y, kind) in kills {
            self.bump_combo();
            let (pts, col, pcount, nova_gain) = match kind {
                EnemyKind::Dart => (100, CYAN, 12, 4.0),
                EnemyKind::Swarmer => (120, LIME, 12, 4.0),
                EnemyKind::Spinner => (220, GOLD, 18, 7.0),
                EnemyKind::Sniper => (250, MAGENTA, 18, 7.0),
                EnemyKind::Cruiser => (450, CRIMSON, 28, 12.0),
                EnemyKind::Boss => (2500, MAGENTA, 64, 40.0),
            };
            self.add_score(pts);
            self.nova = (self.nova + nova_gain).min(100.0);
            self.spawn_particles(x, y, pcount, col, if kind == EnemyKind::Boss { 520.0 } else { 300.0 });
            if kind == EnemyKind::Boss {
                self.boss_active = false;
                self.wave += 1;
                self.shake = 26.0;
                self.spawn_shockwave(x, y, 640.0, GOLD, 14.0);
                self.spawn_shockwave(x, y, 420.0, MAGENTA, 9.0);
                self.ebullets.clear();
                self.sfx.play(520, 220, 0);
                // Boss drops 2 powerups
                self.maybe_drop_powerup(x - 40.0, y, EnemyKind::Boss);
                self.maybe_drop_powerup(x + 40.0, y, EnemyKind::Boss);
            } else {
                if kind == EnemyKind::Cruiser {
                    self.shake = self.shake.max(9.0);
                    self.spawn_shockwave(x, y, 160.0, CRIMSON, 6.0);
                }
                self.sfx.play(260, 45, 70);
                self.maybe_drop_powerup(x, y, kind);
            }
        }

        // Power-ups (with magnetic pull!)
        let mut picked = Vec::new();
        for (idx, p) in self.powerups.iter_mut().enumerate() {
            p.age += dt;
            let dx = self.px - p.x;
            let dy = self.py - p.y;
            let d = dx.hypot(dy);
            if d < 220.0 {
                let pull = (1.0 - d / 220.0) * 620.0 + 180.0;
                p.x += dx / d.max(1.0) * pull * dt;
                p.y += dy / d.max(1.0) * pull * dt;
            } else {
                p.y += p.vy * dt;
            }
            if d < 54.0 {
                picked.push((idx, p.kind, p.x, p.y));
            }
        }
        for &(idx, kind, x, y) in picked.iter().rev() {
            self.powerups.remove(idx);
            match kind {
                PowerKind::Weapon => {
                    self.weapon_lvl = (self.weapon_lvl + 1).min(4);
                    self.add_score(300);
                    self.spawn_shockwave(x, y, 130.0, CYAN, 5.0);
                    self.sfx.play(1040, 90, 0);
                }
                PowerKind::Shield => {
                    self.shield = true;
                    if self.hp < self.max_hp {
                        self.hp += 1;
                    }
                    self.spawn_shockwave(x, y, 150.0, LIME, 5.0);
                    self.sfx.play(880, 90, 0);
                }
                PowerKind::Nova => {
                    self.nova = (self.nova + 38.0).min(100.0);
                    self.spawn_shockwave(x, y, 140.0, MAGENTA, 5.0);
                    self.sfx.play(960, 90, 0);
                }
                PowerKind::Gem => {
                    self.bump_combo();
                    self.add_score(500);
                    self.spawn_particles(x, y, 14, GOLD, 220.0);
                    self.sfx.play(1240, 70, 0);
                }
            }
        }
        self.powerups.retain(|p| p.y < HF + 60.0);

        // Enemy bullets & enemy hulls vs player hitbox (forgiving 16px core!)
        let mut hit = false;
        self.ebullets.retain(|b| {
            if (b.x - self.px).hypot(b.y - self.py) < 16.0 + b.radius {
                hit = true;
                false
            } else {
                true
            }
        });
        for e in &self.enemies {
            if (e.x - self.px).hypot(e.y - self.py) < 18.0 + e.radius * 0.72 {
                hit = true;
                break;
            }
        }
        if hit {
            self.damage_player();
        }
    }

    fn draw_ship(&self, c: &mut Canvas, x: f32, y: f32, ox: f32, oy: f32) {
        let sx = x + ox;
        let sy = y + oy;
        // Blink when invulnerable
        if self.invuln > 0.0 && ((self.time * 20.0) as u32) % 2 == 0 {
            return;
        }
        // Engine flame
        let flame = 22.0 + (self.time * 42.0).sin() * 9.0;
        c.triangle([[sx - 12.0, sy + 28.0], [sx + 12.0, sy + 28.0], [sx, sy + 28.0 + flame]], CYAN);
        c.triangle([[sx - 6.0, sy + 28.0], [sx + 6.0, sy + 28.0], [sx, sy + 24.0 + flame * 0.65]], WHITE);

        // Outer neon wings
        c.triangle([[sx, sy - 42.0], [sx - 40.0, sy + 26.0], [sx - 10.0, sy + 18.0]], VIOLET);
        c.triangle([[sx, sy - 42.0], [sx + 40.0, sy + 26.0], [sx + 10.0, sy + 18.0]], VIOLET);
        // Inner sleek fuselage
        c.triangle([[sx, sy - 46.0], [sx - 18.0, sy + 28.0], [sx + 18.0, sy + 28.0]], WHITE);
        // Cockpit glow
        c.circle(sx, sy - 6.0, 9.0, CYAN);
        c.circle(sx, sy - 8.0, 4.5, WHITE);

        // Shield energy ring
        if self.shield {
            let pulse = 54.0 + (self.time * 6.0).sin() * 3.0;
            c.ring(sx, sy, pulse, 3.5, CYAN);
        }
    }

    fn draw(&self, c: &mut Canvas, bg: &Canvas, f: &Fonts, t: &Typography) {
        let (ox, oy) = if self.shake > 0.5 {
            let a = self.time * 97.0;
            (a.cos() * self.shake, a.sin() * self.shake)
        } else {
            (0.0, 0.0)
        };

        // Fast memcpy of pre-rendered space gradient background
        c.px.copy_from_slice(&bg.px);

        // Subtle scrolling cyber grid (horizontal lines only; verticals baked into bg)
        let mut y = self.grid_y;
        while y < HF {
            c.fill(Rect::new(0, y as i32, W as i32, y as i32 + 2), GRID_COL);
            y += 90.0;
        }

        // Parallax starfield
        for s in &self.stars {
            let col = match s.layer {
                0 => VIOLET_DIM,
                1 => MUTED,
                _ => WHITE,
            };
            let sz = s.size as i32;
            c.fill(Rect::new(s.x as i32, s.y as i32, s.x as i32 + sz, s.y as i32 + sz * 2), col);
        }

        // Shockwaves
        for w in &self.waves {
            c.ring(w.x + ox, w.y + oy, w.r, w.width, w.color);
        }

        // Power-ups
        for p in &self.powerups {
            let (col, sym) = match p.kind {
                PowerKind::Weapon => (CYAN, "W"),
                PowerKind::Shield => (LIME, "S"),
                PowerKind::Nova => (MAGENTA, "N"),
                PowerKind::Gem => (GOLD, "★"),
            };
            let px = p.x + ox;
            let py = p.y + oy;
            c.circle(px, py, 22.0, PANEL);
            c.ring(px, py, 22.0, 4.0, col);
            f.bold(22.0).centered(c, sym, (px - 22.0) as i32, (px + 22.0) as i32, (py + 8.0) as i32, col);
        }

        // Player bullets
        for b in &self.bullets {
            let bx = (b.x + ox) as i32;
            let by = (b.y + oy) as i32;
            c.round_rect(Rect::new(bx - 4, by - 16, bx + 4, by + 16), 4.0, b.color);
        }

        // Enemies
        for e in &self.enemies {
            let ex = e.x + ox;
            let ey = e.y + oy;
            let flash = e.hit_flash > 0.0;
            match e.kind {
                EnemyKind::Dart => {
                    let col = if flash { WHITE } else { CYAN };
                    c.triangle([[ex, ey + 30.0], [ex - 26.0, ey - 22.0], [ex + 26.0, ey - 22.0]], col);
                    c.circle(ex, ey - 4.0, 7.0, BG_TOP);
                }
                EnemyKind::Spinner => {
                    let col = if flash { WHITE } else { GOLD };
                    c.ring(ex, ey, 30.0, 7.0, col);
                    c.circle(ex, ey, 14.0, MAGENTA);
                    for k in 0..4 {
                        let a = e.phase + k as f32 * (TAU / 4.0);
                        c.line(ex, ey, ex + a.cos() * 34.0, ey + a.sin() * 34.0, 5.0, col);
                    }
                }
                EnemyKind::Swarmer => {
                    let col = if flash { WHITE } else { LIME };
                    c.circle(ex, ey, 22.0, col);
                    c.circle(ex, ey, 10.0, BG_TOP);
                }
                EnemyKind::Sniper => {
                    let col = if flash { WHITE } else { MAGENTA };
                    // Telegraph sightline right before firing
                    if e.fire_cd < 0.45 {
                        c.line(ex, ey + 24.0, self.px + ox, self.py + oy, 2.5, MAGENTA);
                    }
                    c.triangle([[ex, ey + 34.0], [ex - 24.0, ey - 26.0], [ex + 24.0, ey - 26.0]], col);
                    c.circle(ex, ey, 9.0, WHITE);
                }
                EnemyKind::Cruiser => {
                    let col = if flash { WHITE } else { CRIMSON };
                    c.round_rect(Rect::new((ex - 44.0) as i32, (ey - 34.0) as i32, (ex + 44.0) as i32, (ey + 34.0) as i32), 14.0, col);
                    c.circle(ex, ey, 18.0, GOLD);
                    // Mini HP bar
                    let frac = (e.hp.max(0) as f32 / e.max_hp as f32).clamp(0.0, 1.0);
                    c.fill(Rect::new((ex - 40.0) as i32, (ey - 46.0) as i32, (ex + 40.0) as i32, (ey - 40.0) as i32), PANEL);
                    c.fill(Rect::new((ex - 40.0) as i32, (ey - 46.0) as i32, (ex - 40.0 + 80.0 * frac) as i32, (ey - 40.0) as i32), GOLD);
                }
                EnemyKind::Boss => {
                    let enraged = e.hp < e.max_hp / 2;
                    let col = if flash { WHITE } else if enraged { MAGENTA } else { CRIMSON };
                    // Massive armored wings
                    c.triangle([[ex - 115.0, ey - 10.0], [ex - 25.0, ey - 65.0], [ex - 35.0, ey + 55.0]], VIOLET);
                    c.triangle([[ex + 115.0, ey - 10.0], [ex + 25.0, ey - 65.0], [ex + 35.0, ey + 55.0]], VIOLET);
                    c.round_rect(Rect::new((ex - 72.0) as i32, (ey - 60.0) as i32, (ex + 72.0) as i32, (ey + 60.0) as i32), 24.0, col);
                    c.circle(ex, ey, 28.0, GOLD);
                    c.circle(ex, ey, 14.0, WHITE);
                    c.circle(ex - 68.0, ey + 34.0, 14.0, CYAN);
                    c.circle(ex + 68.0, ey + 34.0, 14.0, CYAN);
                    // Boss HP bar at top
                    let frac = (e.hp.max(0) as f32 / e.max_hp as f32).clamp(0.0, 1.0);
                    let bar = Rect::new(60, 124, 660, 146);
                    c.round_rect(bar, 10.0, PANEL);
                    c.round_rect(Rect::new(bar.x0, bar.y0, bar.x0 + (bar.width() as f32 * frac) as i32, bar.y1), 10.0, col);
                    f.bold(20.0).centered(c, "VOID LEVIATHAN", 0, W as i32, 174, col);
                }
            }
        }

        // Enemy bullets
        for b in &self.ebullets {
            c.circle(b.x + ox, b.y + oy, b.radius + 2.0, b.color);
            c.circle(b.x + ox, b.y + oy, b.radius * 0.5, WHITE);
        }

        // Particles
        for p in &self.particles {
            let a = (p.life / p.max_life).clamp(0.0, 1.0);
            let r = (p.size * a).max(1.5);
            c.circle(p.x + ox, p.y + oy, r, p.color);
        }

        // Player ship
        self.draw_ship(c, self.px, self.py, ox, oy);

        if matches!(self.mode, Mode::Playing | Mode::Paused) {
            if self.mode == Mode::Playing {
                game::pause(c, PAUSE_KEY[0], PAUSE_KEY[1], self.pause);
            }
            // Score & Wave
            let score_s = format!("{}", self.score);
            f.bold(40.0).centered(c, &score_s, 170, 550, 124, WHITE);
            let sub = format!("WAVE {}  ·  LVL {}", self.wave, self.weapon_lvl);
            f.medium(20.0).centered(c, &sub, 170, 550, 152, MUTED);

            // Combo badge
            if self.combo > 1 {
                let cs = format!("x{}", self.combo);
                f.bold(34.0).centered(c, &cs, 555, 705, 126, GOLD);
            }

            // Bottom-left HP pips + Nova bar
            for i in 0..self.max_hp {
                let r = Rect::new(30 + i * 38, 1518, 60 + i * 38, 1546);
                c.round_rect(r, 8.0, if i < self.hp { CRIMSON } else { PANEL });
            }
            if self.shield {
                f.bold(20.0).draw(c, "SHIELD ON", 30, 1502, CYAN);
            }

            // Bottom-right NOVA BLAST button
            let ready = self.nova >= 100.0;
            let btn_col = if ready {
                if ((self.time * 8.0) as u32) % 2 == 0 { MAGENTA } else { VIOLET }
            } else {
                PANEL
            };
            c.round_rect(NOVA_BTN, 24.0, btn_col);
            let frac = (self.nova / 100.0).clamp(0.0, 1.0);
            if !ready {
                let fill_w = (NOVA_BTN.width() as f32 * frac) as i32;
                c.round_rect(Rect::new(NOVA_BTN.x0, NOVA_BTN.y1 - 14, NOVA_BTN.x0 + fill_w, NOVA_BTN.y1), 6.0, VIOLET);
            }
            f.bold(24.0).centered(c, if ready { "NOVA!" } else { "NOVA" }, NOVA_BTN.x0, NOVA_BTN.x1, 1495, WHITE);
            let pct = format!("{}%", self.nova as u32);
            f.medium(20.0).centered(c, &pct, NOVA_BTN.x0, NOVA_BTN.x1, 1532, if ready { WHITE } else { MUTED });
        }
        self.shown.draw(c, t);
    }
}

fn main() {
    let mut screen = Screen::open().expect("no screen");
    let events = violet::events().expect("no events");
    let (fonts, type_) = (Fonts::load(), Typography::load());
    let mut frame = screen.canvas();
    let mut bg = Canvas::new(W, H);
    bg.gradient(bg.bounds(), BG_TOP, BG_BOT);
    for gx in (90..W as i32).step_by(90) {
        bg.fill(Rect::new(gx, 0, gx + 1, H as i32), GRID_COL);
    }
    let mut game = Game::new();
    let mut focused = true;
    let mut last = Instant::now();

    loop {
        let wait = Duration::from_millis(if focused { 16 } else { 250 });
        loop {
            let ev = if last.elapsed() >= wait {
                events.try_recv().map_err(|_| mpsc::RecvTimeoutError::Timeout)
            } else {
                events.recv_timeout(wait.saturating_sub(last.elapsed()))
            };
            match ev {
                Ok(e) if e.focus_gained() => {
                    focused = true;
                    fp::refresh();
                    last = Instant::now();
                }
                Ok(e) if e.kind == LIFECYCLE && e.value == FOCUS_LOST => {
                    focused = false;
                    game.touching = false;
                    game.pause = Pressed::default();
                    game.shown.let_go();
                    // (nobody flies meanwhile: whoever comes back begins when they are ready)
                    if game.mode == Mode::Playing {
                        save_best(game.best);
                        game.mode = Mode::Paused;
                    }
                }
                // (a key does its work as the finger lifts, as everywhere)
                Ok(e) if matches!(e.kind, TOUCH_DOWN | TOUCH_MOVE | TOUCH_UP) && game.mode != Mode::Playing => {
                    if game.shown.touch(e.kind, e.x as f32 / fp::SCALE, e.y as f32 / fp::SCALE) {
                        if game.mode == Mode::Paused { game.mode = Mode::Playing } else { game.start_run() }
                    }
                }
                Ok(e) if game.pause.tone > 0.0 && matches!(e.kind, TOUCH_MOVE | TOUCH_UP) => {
                    let on = game::on_pause(PAUSE_KEY, e.x as f32 / fp::SCALE, e.y as f32 / fp::SCALE);
                    if e.kind == TOUCH_UP && on {
                        game.mode = Mode::Paused;
                    }
                    if e.kind == TOUCH_UP || !on {
                        game.pause = Pressed::default();
                    }
                }
                Ok(e) if e.kind == TOUCH_DOWN => {
                    if game::on_pause(PAUSE_KEY, e.x as f32 / fp::SCALE, e.y as f32 / fp::SCALE) {
                        game.pause = Pressed { tone: 1.0, grow: 1.0 };
                        fp::feel::haptic("press");
                    } else if NOVA_BTN.inset(-16).contains(e.x, e.y) && game.nova >= 100.0 {
                        game.trigger_nova();
                    } else {
                        game.touching = true;
                        game.target_x = e.x as f32;
                        game.target_y = (e.y as f32 - 95.0).max(TOP_SAFE + 80.0);
                    }
                }
                Ok(e) if e.kind == TOUCH_MOVE && game.mode == Mode::Playing => {
                    game.touching = true;
                    game.target_x = e.x as f32;
                    game.target_y = (e.y as f32 - 95.0).max(TOP_SAFE + 80.0);
                }
                Ok(e) if e.kind == TOUCH_UP => {
                    game.touching = false;
                }
                Ok(_) => {}
                Err(mpsc::RecvTimeoutError::Timeout) => break,
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
        }

        let now = Instant::now();
        let dt = now.duration_since(last).as_secs_f32();
        last = now;
        if !focused {
            continue;
        }
        game.update(dt);
        game.draw(&mut frame, &bg, &fonts, &type_);
        screen.show_all(&frame);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `SHOTS=DIR cargo test -p hypernova pictures`: what it says before a flight, in a pause and after it.
    #[test]
    fn pictures() {
        if !fp::kit::shots::wanted() {
            return;
        }
        let (f, t) = (Fonts::load(), Typography::load());
        let mut bg = Canvas::new(W, H);
        bg.gradient(bg.bounds(), BG_TOP, BG_BOT);
        for (name, mode) in [("1-start", Mode::Title), ("2-flight", Mode::Playing), ("3-pause", Mode::Paused), ("4-lost", Mode::GameOver)] {
            let mut g = Game::new();
            g.best = 48_200;
            g.start_run();
            (0..200).for_each(|_| g.update(0.016));
            (g.score, g.wave) = (12_480, 3);
            g.mode = mode;
            (0..90).for_each(|_| { let says = g.card(); g.shown.step(says, 0.016); });
            let mut c = Canvas::new(W, H);
            g.draw(&mut c, &bg, &f, &t);
            fp::kit::shots::keep(&format!("hypernova-{name}"), &c);
        }
    }

    /// A pause holds everything where it is.
    #[test]
    fn a_pause_holds_everything() {
        let mut g = Game::new();
        g.start_run();
        (0..60).for_each(|_| g.update(0.016));
        g.mode = Mode::Paused;
        let (time, enemies, stars) = (g.time, g.enemies.len(), g.stars.iter().map(|s| s.y).sum::<f32>());
        (0..60).for_each(|_| g.update(0.016));
        assert_eq!((g.time, g.enemies.len(), g.stars.iter().map(|s| s.y).sum::<f32>()), (time, enemies, stars));
        assert_eq!(g.card().map(|c| c.key), Some("Go on".into()));
    }
}
