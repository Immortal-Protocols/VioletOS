//! The run: the vessel, the spheres in it and the rules. The game is wonderdawg's
//! (violetos-meld), rule for rule and with its physics; the numbers are the design's
//! (`interactions::meld`, logical px of a vessel 314 wide), scaled by `k` to the width the
//! vessel really has, as os/apps/meld.js scales them.
//!
//! Where the phone's game has a number the design does not restate (its solver, its floor and
//! its walls), that number is the phone's, in its own device px of a vessel 628 wide: `phone`
//! turns it into ours (half of it is a logical px of the design's 314, times `k`).
//!
//! Nothing here draws or feels: what is to be felt and heard is queued (`felt`, `notes`) for
//! the application to play on the frame it belongs to.
use violet::faceplate::interactions::meld as M;

pub const KINDS: usize = M::TIERS.len();
pub const TOP: usize = KINDS - 1;

/// The phone's solver (violetos-meld `Game::step`): how much of an overlap a pass takes back,
/// the speed under which two that meet do not bounce, the rolling friction between two and how
/// much of it turns them, how a sphere slows on the floor, and the speed under which it no
/// longer bounces there.
const BAUMGARTE: f32 = 0.82;
const BOUNCE_FROM: f32 = 90.0;
const FRICTION: f32 = 0.24;
const FRICTION_MOST: f32 = 0.28;
const SPIN: f32 = 1.6;
const ANGULAR_DAMP: f32 = 0.985;
const FLOOR_SLOWS: f32 = 0.96;
const FLOOR_BOUNCE_FROM: f32 = 85.0;
/// A wall turns a sphere that slides down it (radians a second for every phone px a second).
const WALL_SPIN: f32 = 0.004;

/// os/apps/meld.js: the spring that flattens a sphere that lands hard (at most `SQUASH_MOST`,
/// from a hit of `HARD`, by the hit over `SQUASH_PER`), and the hit that is felt (`tick`).
const SQUASH_STIFFNESS: f32 = 290.0;
const SQUASH_DAMPING: f32 = 20.0;
const SQUASH_MOST: f32 = 0.16;
const SQUASH_LIMIT: f32 = 0.18;
const SQUASH_PER: f32 = 3000.0;
const HARD: f32 = 260.0;
const FELT_LANDING: f32 = 320.0;
/// The white a new sphere is born with fades at this rate a second.
const HOT_FADES: f32 = 4.5;
/// The scale a dropped sphere starts at, and how fast it grows to its size (the phone's).
const DROPPED_POP: (f32, f32) = (0.92, 1.4);
/// A new sphere is born a little stretched up (meld.js `sq: -0.12`).
const BORN_STRETCHED: f32 = -0.12;
/// How far a supernova throws (logical px of the design's vessel) and how hard; its ring.
const NOVA_REACH: f32 = 210.0;
const NOVA_PUSH: f32 = 260.0;
const NOVA_LIFT: f32 = 70.0;
const NOVA_RADIUS: f32 = 70.0;
/// Drops: their speed, how they fall and slow, how they are thrown up, their size.
const DROP_SPEED: (f32, f32) = (90.0, 210.0);
const DROP_FALL: f32 = 520.0;
const DROP_DRAG: f32 = 0.985;
const DROP_LIFT: f32 = 60.0;
const DROP_SIZE: (f32, f32) = (1.4, 2.6);
/// A sphere is handed out with this sideways nudge at most, and this speed down.
const DROP_JITTER: f32 = 1.0;
const DROP_FALLS: f32 = 30.0;
/// The new sphere of a meld takes this share of the speed of the two, and is sent up a little.
const MELD_CARRIES: (f32, f32) = (0.38, 0.35);
const MELD_LIFT: f32 = 47.0;
const MELD_SPEED: (f32, f32) = (-130.0, 40.0);
/// The points rise and fade (round 30: rising 34).
pub const POINTS_RISE: f32 = 34.0;

pub fn name(tier: usize) -> &'static str {
    M::TIERS[tier.min(TOP)].0
}

pub fn points(tier: usize) -> u32 {
    M::TIERS[tier.min(TOP)].2 as u32
}

/// A kind's radius in the design's own logical px (at a vessel 314 wide).
pub fn radius(tier: usize) -> f32 {
    M::TIERS[tier.min(TOP)].1
}

/// The phone's fast deterministic chances (violetos-meld `Rng`).
#[derive(Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed.max(0x9e37_79b9_7f4a_7c15))
    }
    fn u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        (x >> 32) as u32
    }
    pub fn f32(&mut self) -> f32 {
        (self.u32() & 0x00ff_ffff) as f32 / 16_777_216.0
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Ball {
    pub id: u32,
    pub tier: usize,
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    /// How far it has turned (the grain turns with it), and how fast.
    pub angle: f32,
    pub spin: f32,
    pub age: f32,
    /// How long it has stood over the line.
    pub over: f32,
    /// The spring it is born on (its scale) and the one that flattens it when it lands.
    pub pop: f32,
    pub pop_v: f32,
    pub sq: f32,
    pub sq_v: f32,
    /// The push a meld near it gave it: drawn only, and it comes back.
    pub ox: f32,
    pub oy: f32,
    pub ovx: f32,
    pub ovy: f32,
    /// White it is born with, fading.
    pub hot: f32,
    gone: bool,
}

/// A ring of light a meld throws: in `shade` (0 the light, 1 the body) of `tier`.
#[derive(Clone, Copy, Debug)]
pub struct Ring {
    pub x: f32,
    pub y: f32,
    pub r0: f32,
    pub r1: f32,
    pub w: f32,
    pub t: f32,
    pub d: f32,
    pub tier: usize,
    pub shade: usize,
}

#[derive(Clone, Copy, Debug)]
pub struct Drop {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub t: f32,
    pub d: f32,
    pub s: f32,
    pub tier: usize,
    pub shade: usize,
}

/// The points a meld gives, rising from where it happened.
#[derive(Clone, Copy, Debug)]
pub struct Points {
    pub x: f32,
    pub y: f32,
    pub pts: u32,
    pub t: f32,
    pub d: f32,
    pub big: bool,
}

/// The two that met, a trace under the new sphere (round 29: 0.07 s, shrinking to half, fading).
#[derive(Clone, Copy, Debug)]
pub struct Trace {
    pub a: (f32, f32, f32),
    pub b: (f32, f32, f32),
    pub x: f32,
    pub y: f32,
    pub tier: usize,
    pub t: f32,
    pub d: f32,
}

/// The white of a supernova (the only flash left: round 29 took it from a meld).
#[derive(Clone, Copy, Debug)]
pub struct Flash {
    pub x: f32,
    pub y: f32,
    pub r: f32,
    pub t: f32,
    pub d: f32,
}

pub struct Run {
    /// The vessel, logical px, and its scale against the design's 314.
    pub w: f32,
    pub h: f32,
    pub k: f32,
    pub balls: Vec<Ball>,
    pub rings: Vec<Ring>,
    pub drops: Vec<Drop>,
    pub pops: Vec<Points>,
    pub traces: Vec<Trace>,
    pub flashes: Vec<Flash>,
    pub score: u32,
    /// The points as they are written: they run up to `score`.
    pub shown: f32,
    /// The largest kind this run has reached.
    pub top: usize,
    /// The sphere in the hand, the next one.
    pub cur: usize,
    pub next: usize,
    pub drop_x: f32,
    pub aiming: bool,
    /// Until a sphere can be dropped again.
    pub cool: f32,
    pub combo: u32,
    pub combo_t: f32,
    pub shake: f32,
    /// 0 to 1: how near a sphere over the line is to ending the run.
    pub danger: f32,
    pub over: bool,
    was_danger: bool,
    pub best: u32,
    pub best_tier: usize,
    /// The record changed: it is to be kept.
    pub record_changed: bool,
    /// What is said at the vessel's top left, and for how much longer (seconds).
    pub said: Option<(String, f32)>,
    /// Reduce motion: no trace, no drops, no push.
    pub reduced: bool,
    /// Touch signals to play and notes to sound (kind, chain), in order, since last taken.
    pub felt: Vec<&'static str>,
    pub notes: Vec<(usize, u32)>,
    rng: Rng,
    id: u32,
}

impl Run {
    pub fn new(w: f32, h: f32, seed: u64, best: u32, best_tier: usize) -> Self {
        let mut run = Run {
            w,
            h,
            k: w / M::vessel::WIDTH,
            balls: Vec::with_capacity(64),
            rings: Vec::new(),
            drops: Vec::new(),
            pops: Vec::new(),
            traces: Vec::new(),
            flashes: Vec::new(),
            score: 0,
            shown: 0.0,
            top: 0,
            cur: 0,
            next: 0,
            drop_x: w / 2.0,
            aiming: false,
            cool: 0.0,
            combo: 0,
            combo_t: 0.0,
            shake: 0.0,
            danger: 0.0,
            over: false,
            was_danger: false,
            best,
            best_tier: best_tier.min(TOP),
            record_changed: false,
            said: None,
            reduced: false,
            felt: Vec::new(),
            notes: Vec::new(),
            rng: Rng::new(seed),
            id: 1,
        };
        run.reset();
        run
    }

    /// A new run (the record stays).
    pub fn reset(&mut self) {
        self.balls.clear();
        self.rings.clear();
        self.drops.clear();
        self.pops.clear();
        self.traces.clear();
        self.flashes.clear();
        self.score = 0;
        self.shown = 0.0;
        self.top = 0;
        self.cur = self.hand(0);
        self.next = self.hand(0);
        self.drop_x = self.w / 2.0;
        self.aiming = false;
        self.cool = 0.0;
        self.combo = 0;
        self.combo_t = 0.0;
        self.shake = 0.0;
        self.danger = 0.0;
        self.over = false;
        self.was_danger = false;
        self.said = None;
    }

    /// A number of the phone's (device px of a vessel 628 wide, or px a second) in ours.
    fn phone(&self, v: f32) -> f32 {
        v * 0.5 * self.k
    }

    /// A kind's radius in this vessel.
    pub fn r(&self, tier: usize) -> f32 {
        radius(tier) * self.k
    }

    /// The line: 41 under the top of the design's vessel, counted from the floor.
    pub fn line_y(&self) -> f32 {
        self.h - (M::vessel::HEIGHT - M::vessel::LINE) * self.k
    }

    /// Where the sphere in the hand hangs: 25 over the design's vessel top.
    pub fn hold_y(&self) -> f32 {
        (self.r(4) + 4.0).max(self.line_y() - (M::vessel::LINE + M::vessel::HOLD) * self.k)
    }

    pub fn clamp_x(&self, x: f32, tier: usize) -> f32 {
        let r = self.r(tier);
        x.clamp(r + 2.0, (self.w - r - 2.0).max(r + 2.0))
    }

    /// What is handed out: the first three kinds, four from Citron on, five from Lagoon on.
    fn hand(&mut self, reached: usize) -> usize {
        let row = M::HANDS.iter().rev().find(|(from, _)| reached as f32 >= *from).map_or(M::HANDS[0].1, |r| r.1);
        let roll = self.rng.f32() * 100.0;
        let mut sum = 0.0;
        for (i, share) in row.iter().enumerate() {
            sum += share;
            if roll < sum {
                return i;
            }
        }
        0
    }

    fn ball(&mut self, tier: usize, x: f32, y: f32, vx: f32, vy: f32, melded: bool) -> Ball {
        let id = self.id;
        self.id = self.id.wrapping_add(1);
        let angle = self.rng.f32() * std::f32::consts::TAU;
        let (pop, pop_v) = if melded { (M::impact::pop::FROM, M::impact::pop::SPEED) } else { DROPPED_POP };
        Ball {
            id,
            tier,
            x,
            y,
            vx,
            vy,
            angle,
            spin: 0.0,
            age: 0.0,
            over: 0.0,
            pop,
            pop_v,
            sq: if melded { BORN_STRETCHED } else { 0.0 },
            sq_v: 0.0,
            ox: 0.0,
            oy: 0.0,
            ovx: 0.0,
            ovy: 0.0,
            // (no white on a new sphere: round 29, "a meld: no hold, no flash", and meld.js has none)
            hot: 0.0,
            gone: false,
        }
    }

    /// Put a sphere of `tier` in the vessel at rest (for a test).
    #[cfg(test)]
    pub fn place(&mut self, tier: usize, x: f32, y: f32) {
        let b = self.ball(tier, x, y, 0.0, 0.0, false);
        self.balls.push(Ball { pop: 1.0, pop_v: 0.0, ..b });
        self.top = self.top.max(tier);
    }

    /// Let go of the sphere in the hand. False when it cannot be dropped yet.
    pub fn drop(&mut self) -> bool {
        if self.over || self.cool > 0.0 {
            return false;
        }
        let (x, y) = (self.clamp_x(self.drop_x, self.cur), self.hold_y());
        let jitter = (self.rng.f32() - 0.5) * 2.0 * DROP_JITTER * self.k;
        let b = self.ball(self.cur, x, y, jitter, DROP_FALLS * self.k, false);
        self.balls.push(b);
        self.cur = self.next;
        self.next = self.hand(self.top);
        self.drop_x = self.clamp_x(self.drop_x, self.cur);
        self.cool = M::COOLDOWN;
        self.felt.push(M::feel::DROP);
        true
    }

    /// Where the sphere in the hand will first touch the floor or another sphere.
    pub fn landing(&self, x: f32, r: f32) -> f32 {
        let mut y = self.h - r;
        for b in &self.balls {
            let (dx, rr) = (b.x - x, r + self.r(b.tier));
            if dx.abs() < rr {
                y = y.min(b.y - (rr * rr - dx * dx).sqrt());
            }
        }
        y
    }

    fn say(&mut self, text: String, seconds: f32) {
        self.said = Some((text, seconds));
    }

    fn keep(&mut self) {
        if self.score > self.best || self.top > self.best_tier {
            self.best = self.best.max(self.score);
            self.best_tier = self.best_tier.max(self.top);
            self.record_changed = true;
        }
    }

    /// What a meld does (interactions.meld.impact, round 29): at (x, y) the two that met (a, b)
    /// became one of `tier`.
    fn melded(&mut self, x: f32, y: f32, tier: usize, pts: u32, chain: u32, nova: bool, a: &Ball, b: &Ball) {
        let k = self.k;
        let r = if nova { NOVA_RADIUS * k } else { self.r(tier) };
        let h = M::impact::HOLD;
        // (round 29: nothing waits; the hold is kept as the design's numbers have it, all naught)
        let still = if self.reduced { 0.0 } else { h[3].min(h[0] + tier as f32 * h[1] + (chain as f32 - 1.0) * h[2]) * if nova { 1.6 } else { 1.0 } };
        let old = if nova { TOP } else { tier - 1 };
        if !self.reduced {
            self.traces.push(Trace { a: (a.x, a.y, a.angle), b: (b.x, b.y, b.angle), x, y, tier: old, t: 0.0, d: M::impact::GATHER.max(still) });
        }
        if M::impact::FLASH > 0.0 || nova {
            let d = if M::impact::FLASH > 0.0 { M::impact::FLASH } else { 0.2 } + still;
            self.flashes.push(Flash { x, y, r: r * if nova { 2.4 } else { 1.25 }, t: 0.0, d });
        }
        let ring = M::impact::ring::TO;
        self.rings.push(Ring { x, y, r0: r * M::impact::ring::FROM, r1: r * if nova { 3.4 } else { ring }, w: r * M::impact::ring::WIDTH, t: -still, d: if nova { 0.7 } else { M::impact::ring::TIME }, tier, shade: 0 });
        if tier >= 5 || chain >= 3 || nova {
            self.rings.push(Ring { x, y, r0: r * 0.6, r1: r * if nova { 2.6 } else { 1.7 }, w: r * 0.12, t: -still - 0.07, d: 0.5, tier, shade: 1 });
        }
        let dr = M::impact::DROPS;
        let n = if self.reduced { 0 } else if nova { 44 } else { dr[3].min(dr[0] + tier as f32 * dr[1] + (chain.min(4) as f32) * dr[2]) as usize };
        for i in 0..n {
            let an = self.rng.f32() * std::f32::consts::TAU;
            let v = (DROP_SPEED.0 + self.rng.f32() * DROP_SPEED.1) * k * if nova { 1.6 } else { 1.0 } * (1.0 + tier as f32 * 0.05);
            let (c, s) = (an.cos(), an.sin());
            let d = 0.4 + self.rng.f32() * 0.35;
            let size = (DROP_SIZE.0 + self.rng.f32() * DROP_SIZE.1) * k * (1.0 + tier as f32 * 0.06);
            // in the colours of both kinds: two of every three the new one's
            self.drops.push(Drop { x: x + c * r * 0.5, y: y + s * r * 0.5, vx: c * v, vy: s * v - DROP_LIFT * k, t: -still, d, s: size, tier: if i % 3 != 0 { tier } else { old }, shade: i % 2 });
        }
        // every sphere near is pushed aside, and comes back (drawn only)
        if !self.reduced {
            let nudge = M::impact::nudge::SPEED;
            let reach = r * M::impact::nudge::REACH * if nova { 1.5 } else { 1.0 };
            let speed = (nudge[0] + tier as f32 * nudge[1] + (chain as f32 - 1.0) * nudge[2]) * k;
            for o in self.balls.iter_mut().filter(|o| !o.gone) {
                let (dx, dy) = (o.x - x, o.y - y);
                let d = dx.hypot(dy);
                if d < 1.0 || d > reach {
                    continue;
                }
                let f = (1.0 - d / reach) * speed;
                o.ovx += dx / d * f;
                o.ovy += dy / d * f;
            }
        }
        let big = chain >= 2 || tier >= 6 || nova;
        self.pops.push(Points { x, y: y - r * 0.4, pts, t: -still, d: if chain >= 2 || nova { 1.05 } else { 0.72 }, big });
        let sh = M::impact::SHAKE;
        if nova {
            self.shake = 10.0;
        } else if tier >= 3 || chain >= 2 {
            self.shake = self.shake.max(sh[3].min(sh[0] + (tier as f32 - 2.0).max(0.0) * sh[1] + (chain as f32 - 1.0) * sh[2]));
        }
        self.notes.push((tier, chain));
    }

    /// Is anything still to change by itself: an effect, a timer, a spring, a sphere new or
    /// over the line. (Whether the spheres still move is seen in what is drawn: `pose_key`.)
    pub fn busy(&self) -> bool {
        self.cool > 0.0
            || self.combo_t > 0.0
            || self.shake > 0.0
            || self.said.is_some()
            || self.score as f32 != self.shown
            || !self.rings.is_empty()
            || !self.drops.is_empty()
            || !self.pops.is_empty()
            || !self.traces.is_empty()
            || !self.flashes.is_empty()
            || (!self.over && self.danger > 0.0)
            || self.balls.iter().any(|b| {
                b.age < M::line::SETTLE || b.over > 0.0 || b.pop != 1.0 || b.sq != 0.0 || b.hot > 0.0 || b.ox != 0.0 || b.oy != 0.0
            })
    }

    /// The run `dt` seconds on (dt is kept within 1 ms and 33 ms, as the design keeps it).
    pub fn step(&mut self, dt: f32) {
        let dt = dt.clamp(0.001, 0.033);
        let k = self.k;
        self.cool = (self.cool - dt).max(0.0);
        self.shown += (self.score as f32 - self.shown) * (dt * 12.0).min(1.0);
        if (self.score as f32 - self.shown).abs() < 0.5 {
            self.shown = self.score as f32;
        }
        if self.combo_t > 0.0 {
            self.combo_t -= dt;
            if self.combo_t <= 0.0 {
                self.combo_t = 0.0;
                self.combo = 0;
            }
        }
        self.shake *= (-dt * 16.0).exp();
        if self.shake < 0.15 {
            self.shake = 0.0;
        }
        if let Some((_, left)) = self.said.as_mut() {
            *left -= dt;
            if *left <= 0.0 {
                self.said = None;
            }
        }
        for o in &mut self.rings {
            o.t += dt;
        }
        self.rings.retain(|o| o.t < o.d);
        for o in &mut self.drops {
            o.t += dt;
            if o.t > 0.0 {
                o.x += o.vx * dt;
                o.y += o.vy * dt;
                o.vy += DROP_FALL * k * dt;
                o.vx *= DROP_DRAG;
            }
        }
        self.drops.retain(|o| o.t < o.d);
        for o in &mut self.pops {
            o.t += dt;
        }
        self.pops.retain(|o| o.t < o.d);
        for o in &mut self.traces {
            o.t += dt;
        }
        self.traces.retain(|o| o.t < o.d);
        for o in &mut self.flashes {
            o.t += dt;
        }
        self.flashes.retain(|o| o.t < o.d);
        // the push a meld gives the spheres near it: drawn only, and it comes back
        let (ns, nd) = (M::impact::nudge::STIFFNESS, M::impact::nudge::DAMPING);
        for b in &mut self.balls {
            if b.ox == 0.0 && b.oy == 0.0 && b.ovx == 0.0 && b.ovy == 0.0 {
                continue;
            }
            b.ovx += (-b.ox * ns - b.ovx * nd) * dt;
            b.ovy += (-b.oy * ns - b.ovy * nd) * dt;
            b.ox += b.ovx * dt;
            b.oy += b.ovy * dt;
            if b.ox.abs() + b.oy.abs() + b.ovx.abs() + b.ovy.abs() < 0.05 {
                (b.ox, b.oy, b.ovx, b.ovy) = (0.0, 0.0, 0.0, 0.0);
            }
        }
        if self.over {
            return;
        }
        let landed = self.physics(dt);
        if landed > FELT_LANDING * k {
            self.felt.push(M::feel::LAND);
        }
        // the springs of a sphere (it springs up when it is made, and is flattened when it
        // lands), and the line
        let (ps, pd) = (M::impact::pop::STIFFNESS, M::impact::pop::DAMPING);
        let line = self.line_y();
        let mut most = 0.0f32;
        for b in &mut self.balls {
            b.pop_v += ((1.0 - b.pop) * ps - b.pop_v * pd) * dt;
            b.pop = (b.pop + b.pop_v * dt).clamp(0.3, 1.4);
            if (1.0 - b.pop).abs() < 0.0005 && b.pop_v.abs() < 0.005 {
                (b.pop, b.pop_v) = (1.0, 0.0);
            }
            b.sq_v += (-b.sq * SQUASH_STIFFNESS - b.sq_v * SQUASH_DAMPING) * dt;
            b.sq = (b.sq + b.sq_v * dt).clamp(-SQUASH_LIMIT, SQUASH_LIMIT);
            if b.sq.abs() < 0.0005 && b.sq_v.abs() < 0.005 {
                (b.sq, b.sq_v) = (0.0, 0.0);
            }
            b.hot = (b.hot - dt * HOT_FADES).max(0.0);
            if b.age > M::line::SETTLE && b.y - radius(b.tier) * k < line {
                b.over += dt;
                most = most.max(b.over);
            } else {
                b.over = (b.over - dt * M::line::FORGIVES).max(0.0);
            }
        }
        self.danger = (most / M::line::ENDS).min(1.0);
        if (self.danger > 0.02) != self.was_danger {
            self.was_danger = self.danger > 0.02;
            if self.was_danger {
                self.felt.push(M::feel::LINE);
            }
        }
        if most >= M::line::ENDS {
            self.over = true;
            self.aiming = false;
            self.keep();
            self.felt.push(M::feel::END);
        }
    }

    /// Four substeps of six passes (the phone's solver). Returns the hardest landing.
    fn physics(&mut self, dt: f32) -> f32 {
        let k = self.k;
        let substeps = M::SUBSTEPS as usize;
        let sub = dt / M::SUBSTEPS;
        let (g, e) = (M::GRAVITY * k, M::RESTITUTION);
        let (bounce_from, floor_from, hard) = (self.phone(BOUNCE_FROM), self.phone(FLOOR_BOUNCE_FROM), HARD * k);
        let wall_spin = WALL_SPIN * 2.0 / k;
        let (w, h) = (self.w, self.h);
        let mut landed = 0.0f32;
        for _ in 0..substeps {
            for b in &mut self.balls {
                b.age += sub;
                b.vy += g * sub;
                b.vx *= M::DAMP;
                b.vy *= M::DAMP;
                b.spin *= ANGULAR_DAMP;
                b.x += b.vx * sub;
                b.y += b.vy * sub;
                b.angle += b.spin * sub;
            }
            let mut merges: Vec<(usize, usize)> = Vec::new();
            for it in 0..M::ITERATIONS as usize {
                let n = self.balls.len();
                for i in 0..n {
                    if self.balls[i].gone {
                        continue;
                    }
                    for j in (i + 1)..n {
                        if self.balls[j].gone {
                            continue;
                        }
                        let (a, b) = (self.balls[i], self.balls[j]);
                        let (dx, dy) = (b.x - a.x, b.y - a.y);
                        let (ra, rb) = (radius(a.tier) * k, radius(b.tier) * k);
                        let min = ra + rb;
                        let d2 = dx * dx + dy * dy;
                        // two of a kind that touch (within 1.5) meld
                        if it == 0 && a.tier == b.tier && d2 <= (min + 1.5 * k).powi(2) {
                            self.balls[i].gone = true;
                            self.balls[j].gone = true;
                            merges.push((i, j));
                            break;
                        }
                        if d2 >= min * min || d2 <= 1e-6 {
                            continue;
                        }
                        let d = d2.sqrt();
                        let (nx, ny) = (dx / d, dy / d);
                        let pen = min - d;
                        let (ma, mb) = (1.0 / (ra * ra), 1.0 / (rb * rb));
                        let inv = ma + mb;
                        let corr = pen * BAUMGARTE / inv;
                        let (mut a, mut b) = (a, b);
                        a.x -= nx * corr * ma;
                        a.y -= ny * corr * ma;
                        b.x += nx * corr * mb;
                        b.y += ny * corr * mb;
                        let (rvx, rvy) = (b.vx - a.vx, b.vy - a.vy);
                        let vn = rvx * nx + rvy * ny;
                        if vn < 0.0 {
                            let e = if vn < -bounce_from { e } else { 0.0 };
                            let jn = -(1.0 + e) * vn / inv;
                            a.vx -= nx * jn * ma;
                            a.vy -= ny * jn * ma;
                            b.vx += nx * jn * mb;
                            b.vy += ny * jn * mb;
                            // rolling friction, and the turn it gives
                            let (tx, ty) = (-ny, nx);
                            let vt = rvx * tx + rvy * ty;
                            let jt = (-vt * FRICTION / inv).clamp(-jn * FRICTION_MOST, jn * FRICTION_MOST);
                            a.vx -= tx * jt * ma;
                            a.vy -= ty * jt * ma;
                            b.vx += tx * jt * mb;
                            b.vy += ty * jt * mb;
                            a.spin -= jt * ma / ra * SPIN;
                            b.spin += jt * mb / rb * SPIN;
                            // a hard hit flattens both for a moment
                            if vn < -hard {
                                let hit = SQUASH_MOST.min(-vn / (SQUASH_PER * k));
                                for o in [&mut a, &mut b] {
                                    if o.age > 0.05 && o.sq.abs() < 0.04 {
                                        o.sq = hit;
                                        o.sq_v = 0.0;
                                    }
                                }
                                landed = landed.max(-vn);
                            }
                        }
                        self.balls[i] = a;
                        self.balls[j] = b;
                    }
                }
                // the walls and the floor
                for b in self.balls.iter_mut().filter(|b| !b.gone) {
                    let r = radius(b.tier) * k;
                    if b.x - r < 0.0 {
                        b.x = r;
                        if b.vx < 0.0 {
                            b.vx = -b.vx * e;
                            b.spin -= b.vy * wall_spin;
                        }
                    }
                    if b.x + r > w {
                        b.x = w - r;
                        if b.vx > 0.0 {
                            b.vx = -b.vx * e;
                            b.spin += b.vy * wall_spin;
                        }
                    }
                    if b.y + r > h {
                        b.y = h - r;
                        if b.vy > 0.0 {
                            if it == 0 && b.vy > hard {
                                b.sq = SQUASH_MOST.min(b.vy / (SQUASH_PER * k));
                                b.sq_v = 0.0;
                                landed = landed.max(b.vy);
                            }
                            b.vy = if b.vy > floor_from { -b.vy * e } else { 0.0 };
                            b.vx *= FLOOR_SLOWS;
                            // on the floor it rolls
                            b.spin = b.vx / r;
                        }
                    }
                }
            }
            if !merges.is_empty() {
                self.resolve(&merges);
            }
        }
        landed
    }

    /// The melds of a substep: each pair becomes one of the next kind where they met, or, two
    /// of Solaris, a supernova.
    fn resolve(&mut self, merges: &[(usize, usize)]) {
        let k = self.k;
        let mut blasts = Vec::new();
        let mut born = Vec::new();
        for &(i, j) in merges {
            let (a, b) = (self.balls[i], self.balls[j]);
            let (mx, my) = ((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
            self.combo = self.combo.saturating_add(1);
            self.combo_t = M::chain::TIME;
            let chain = self.combo;
            if a.tier < TOP {
                let t2 = a.tier + 1;
                let r = self.r(t2);
                let pts = points(t2) * chain.min(M::chain::MOST as u32);
                self.score = self.score.saturating_add(pts);
                let vy = ((a.vy + b.vy) * MELD_CARRIES.1 - MELD_LIFT * k).clamp(MELD_SPEED.0 * k, MELD_SPEED.1 * k);
                let x = mx.clamp(r, (self.w - r).max(r));
                let y = my.min(self.h - r);
                let ball = self.ball(t2, x, y, (a.vx + b.vx) * MELD_CARRIES.0, vy, true);
                born.push(ball);
                let fresh = t2 > self.top;
                if fresh {
                    self.top = t2;
                    self.say(format!("new · {}", name(t2).to_lowercase()), 1.7);
                } else if chain >= 2 {
                    self.say(format!("chain × {chain}"), 1.15);
                }
                self.melded(mx, my, t2, pts, chain, false, &a, &b);
                self.felt.push(if fresh {
                    M::feel::FRESH
                } else if chain >= 3 {
                    M::feel::CHAIN
                } else {
                    M::feel::MELD
                });
            } else {
                let pts = M::SUPERNOVA as u32 * chain.min(4);
                self.score = self.score.saturating_add(pts);
                self.top = TOP;
                blasts.push((mx, my));
                self.melded(mx, my, TOP, pts, chain, true, &a, &b);
                self.say("supernova".into(), 2.4);
                self.felt.push(M::feel::FRESH);
            }
        }
        self.balls.retain(|b| !b.gone);
        for (bx, by) in blasts {
            for b in &mut self.balls {
                let (dx, dy) = (b.x - bx, b.y - by);
                let d = (10.0 * k).max(dx.hypot(dy));
                if d < NOVA_REACH * k {
                    let push = (1.0 - d / (NOVA_REACH * k)) * NOVA_PUSH * k;
                    b.vx += dx / d * push;
                    b.vy += dy / d * push - NOVA_LIFT * k;
                }
            }
        }
        self.balls.extend(born);
        self.keep();
    }

    /// A run in progress, staged as the design's `ml-demo` stages it for its pictures: the
    /// kinds dropped in a row across the vessel just under the line, 400 steps of 16 ms to
    /// settle, the points given.
    pub fn stage(&mut self, tiers: &[usize], score: u32) {
        self.reset();
        let k = self.k;
        self.rng.f32();
        let mut x = 0.14f32;
        for &t in tiers {
            let y = self.line_y() + 40.0 * k + self.rng.f32() * 20.0;
            let at = self.clamp_x(self.w * x, t);
            let b = self.ball(t, at, y, 0.0, 0.0, false);
            self.balls.push(b);
            x = (x + 0.29) % 0.86 + 0.07;
            self.top = self.top.max(t);
        }
        self.score = score;
        self.shown = score as f32;
        for _ in 0..400 {
            self.step(0.016);
        }
        self.combo = 0;
        self.felt.clear();
        self.notes.clear();
    }

    /// The moment after a meld, staged (the design's `ml-demo` with `meld`): the first sphere
    /// melds with one of its own kind as the second of a chain, `frames` frames ago.
    pub fn stage_meld(&mut self, frames: usize) {
        let Some(a) = self.balls.first().copied() else { return };
        let t2 = (a.tier + 1).min(TOP);
        let r = self.r(a.tier);
        let left = Ball { x: a.x - r, angle: 0.0, ..a };
        let right = Ball { x: a.x + r, angle: 1.0, ..a };
        self.melded(a.x, a.y, t2, points(t2) * 2, 2, false, &left, &right);
        for _ in 0..frames {
            self.step(0.016);
        }
        self.felt.clear();
        self.notes.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: f32 = 336.0;
    const H: f32 = 618.0;

    fn run() -> Run {
        let mut r = Run::new(W, H, 7, 0, 0);
        r.reduced = false;
        r
    }

    fn tick(r: &mut Run, seconds: f32) {
        for _ in 0..(seconds / 0.016) as usize {
            r.step(0.016);
        }
    }

    #[test]
    fn two_of_a_kind_meld_into_the_next_kind() {
        let mut r = run();
        let y = H - r.r(0);
        r.place(0, 150.0, y);
        r.place(0, 150.0 + 2.0 * r.r(0) + 0.5, y);
        r.step(0.016);
        assert_eq!(r.balls.len(), 1, "the two are one");
        assert_eq!(r.balls[0].tier, 1, "Seed and Seed make Berry");
        assert_eq!(r.score, points(1));
        assert_eq!(r.top, 1);
        // it springs up from half its size, and is felt as a kind that is new in this run
        assert!((r.balls[0].pop - M::impact::pop::FROM).abs() < 0.2);
        assert!(r.felt.contains(&M::feel::FRESH));
        assert_eq!(r.said.as_ref().map(|s| s.0.as_str()), Some("new · berry"));
        assert_eq!(r.notes, vec![(1, 1)]);
    }

    #[test]
    fn different_kinds_do_not_meld() {
        let mut r = run();
        r.place(0, 150.0, H - r.r(0));
        r.place(1, 150.0 + r.r(0) + r.r(1) + 0.5, H - r.r(1));
        tick(&mut r, 0.5);
        assert_eq!(r.balls.len(), 2);
        assert_eq!(r.score, 0);
    }

    #[test]
    fn a_meld_within_the_chain_time_counts_that_many_times() {
        let mut r = run();
        // a first meld of Seeds, then within 1.15 s a meld of Berries: the second counts twice
        let y = H - r.r(1);
        r.place(0, 60.0, H - r.r(0));
        r.place(0, 60.0 + 2.0 * r.r(0), H - r.r(0));
        r.step(0.016);
        assert_eq!(r.combo, 1);
        let first = r.score;
        // far from the new Berry, two Berries touching
        r.place(1, 220.0, y);
        r.place(1, 220.0 + 2.0 * r.r(1), y);
        r.step(0.016);
        assert_eq!(r.combo, 2, "a chain of two");
        assert_eq!(r.score - first, points(2) * 2, "the second meld of a chain counts twice");
        assert_eq!(r.said.as_ref().map(|s| s.0.as_str()), Some("new · apricot"));
        // the chain is forgotten 1.15 s after its last meld
        let (mut combo_left, mut steps) = (r.combo_t, 0);
        while r.combo > 0 && steps < 200 {
            r.step(0.016);
            combo_left -= 0.016;
            steps += 1;
        }
        assert_eq!(r.combo, 0);
        assert!(combo_left <= 0.02, "forgotten at the chain's time ({})", M::chain::TIME);
    }

    #[test]
    fn a_chain_counts_at_most_six_times() {
        let mut r = run();
        r.combo = 9;
        r.combo_t = 1.0;
        let y = H - r.r(0);
        r.place(0, 150.0, y);
        r.place(0, 150.0 + 2.0 * r.r(0), y);
        r.step(0.016);
        assert_eq!(r.score, points(1) * M::chain::MOST as u32);
    }

    #[test]
    fn two_of_solaris_are_a_supernova() {
        let mut r = run();
        let (y, rr) = (H - r.r(TOP), r.r(TOP));
        r.place(TOP, rr + 1.0, y);
        r.place(TOP, 3.0 * rr + 1.0, y);
        r.step(0.016);
        assert!(r.balls.is_empty(), "both are gone");
        assert_eq!(r.score, M::SUPERNOVA as u32);
        assert_eq!(r.top, TOP);
    }

    #[test]
    fn a_full_vessel_ends_the_run_at_the_line() {
        // the design's rig (tools/meld-rig.mjs): drops across the vessel, 26 frames apart,
        // until the vessel is full
        let mut r = run();
        let (mut drops, mut warned) = (0, false);
        while drops < 700 && !r.over {
            r.drop_x = (0.08 + (drops as f32 * 0.377) % 0.84) * r.w;
            r.drop();
            r.felt.retain(|f| *f != M::feel::DROP && *f != M::feel::LAND);
            for _ in 0..26 {
                r.step(0.016);
                warned |= r.felt.contains(&M::feel::LINE);
                if r.over {
                    break;
                }
            }
            drops += 1;
        }
        assert!(r.over, "the run never ended");
        assert!(drops > 12, "ended after {drops} drops");
        assert!(warned, "a sphere over the line is a warning");
        assert_eq!(r.felt.last(), Some(&M::feel::END), "the end is an error");
        // not before a sphere old enough has stood over the line for the line's time
        let line = r.line_y();
        let worst = r.balls.iter().filter(|b| b.age > M::line::SETTLE && b.y - r.r(b.tier) < line).map(|b| b.over).fold(0.0, f32::max);
        assert!(worst >= M::line::ENDS, "{worst}");
        assert_eq!(r.danger, 1.0);
        // nothing can be dropped any more
        let n = r.balls.len();
        assert!(!r.drop());
        assert_eq!(r.balls.len(), n);
    }

    #[test]
    fn under_the_line_the_count_goes_back_faster() {
        let mut r = run();
        r.place(0, 100.0, H - r.r(0));
        r.balls[0].age = 2.0;
        r.balls[0].over = 1.0;
        r.step(0.016);
        assert!((r.balls[0].over - (1.0 - 0.016 * M::line::FORGIVES)).abs() < 1e-4);
    }

    #[test]
    fn a_drop_waits_for_the_cooldown() {
        let mut r = run();
        assert!(r.drop());
        assert_eq!(r.felt, vec![M::feel::DROP]);
        assert!(!r.drop(), "not again at once");
        tick(&mut r, M::COOLDOWN + 0.02);
        assert!(r.drop());
        assert_eq!(r.balls.len(), 2);
    }

    #[test]
    fn what_is_handed_out_are_small_kinds() {
        let mut r = run();
        for _ in 0..400 {
            assert!(r.hand(0) < 3);
            assert!(r.hand(3) < 4);
            assert!(r.hand(9) < 5);
        }
    }

    #[test]
    fn hundreds_of_drops_leave_no_bad_number() {
        let mut r = run();
        for i in 0..600 {
            if r.over {
                r.reset();
            }
            r.drop_x = (i as f32 * 53.0) % r.w;
            r.drop();
            tick(&mut r, 0.4);
            for b in &r.balls {
                assert!(b.x.is_finite() && b.y.is_finite() && b.vx.is_finite() && b.vy.is_finite());
                let rr = r.r(b.tier);
                assert!(b.x >= rr - 0.5 && b.x <= r.w - rr + 0.5, "inside the walls");
                assert!(b.y <= r.h - rr + 0.5, "over the floor");
            }
        }
    }

    #[test]
    fn the_landing_is_on_the_sphere_under_it() {
        let mut r = run();
        r.place(3, 168.0, 500.0);
        let (r0, r3) = (r.r(0), r.r(3));
        assert!((r.landing(168.0, r0) - (500.0 - r3 - r0)).abs() < 0.01);
        assert!((r.landing(20.0, r0) - (H - r0)).abs() < 0.01, "else on the floor");
    }

    #[test]
    fn the_meld_moves_on_the_designs_numbers() {
        let mut r = run();
        let y = H - r.r(2);
        r.place(2, 150.0, y);
        r.place(2, 150.0 + 2.0 * r.r(2), y);
        r.step(0.016);
        let ring = r.rings[0];
        let born = r.r(3);
        // round 29: the ring runs from 0.85 to 1.95 radii in 0.38 s, 0.2 radii thick
        assert_eq!(M::impact::ring::FROM, 0.85);
        assert_eq!(M::impact::ring::TO, 1.95);
        assert_eq!(M::impact::ring::TIME, 0.38);
        assert_eq!(M::impact::ring::WIDTH, 0.2);
        assert!((ring.r0 - born * M::impact::ring::FROM).abs() < 1e-4);
        assert!((ring.r1 - born * M::impact::ring::TO).abs() < 1e-4);
        assert!((ring.w - born * M::impact::ring::WIDTH).abs() < 1e-4);
        assert_eq!(ring.d, M::impact::ring::TIME);
        // no hold: the ring, the drops and the points start at once
        assert!(M::impact::HOLD.iter().all(|h| *h == 0.0));
        assert_eq!(M::impact::FLASH, 0.0);
        assert!(r.rings.iter().all(|o| o.t >= 0.0 || o.shade == 1));
        assert!(r.flashes.is_empty(), "a meld has no flash");
        // the trace of the two that met lasts 0.07 s
        assert_eq!(M::impact::GATHER, 0.07);
        assert_eq!(r.traces.len(), 1);
        assert_eq!(r.traces[0].d, M::impact::GATHER);
        // drops: 8 + 2 per kind + 3 per chain step, at most 28
        assert_eq!(M::impact::DROPS, [8.0, 2.0, 3.0, 28.0]);
        assert_eq!(r.drops.len(), (8 + 2 * 3 + 3).min(28));
        // the new sphere springs up from 0.5 of its size on (320, 19)
        assert_eq!(M::impact::pop::FROM, 0.5);
        assert_eq!((M::impact::pop::STIFFNESS, M::impact::pop::DAMPING), (320.0, 19.0));
        let new = r.balls.iter().find(|b| b.tier == 3).expect("the new sphere");
        assert!(new.pop < 1.0);
        // and is at its size, without going far past it, within half a second
        let mut most = 0.0f32;
        for _ in 0..32 {
            r.step(0.016);
            if let Some(b) = r.balls.iter().find(|b| b.tier == 3) {
                most = most.max(b.pop);
            }
        }
        let b = r.balls.iter().find(|b| b.tier == 3).unwrap();
        assert!((b.pop - 1.0).abs() < 0.02, "at its size: {}", b.pop);
        assert!(most < 1.25, "springs past its size a little: {most}");
        // the ring is gone after its time
        assert!(r.rings.iter().all(|o| o.shade == 1), "the first ring is gone after 0.38 s");
    }

    #[test]
    fn neighbours_are_pushed_and_come_back() {
        let mut r = run();
        let y = H - r.r(2);
        r.place(2, 120.0, y);
        r.place(2, 120.0 + 2.0 * r.r(2), y);
        // a neighbour within 2.8 radii of the new Citron
        let near = 120.0 + r.r(2) + r.r(3) * 2.0;
        r.place(0, near, H - r.r(0));
        r.step(0.016);
        let seed = r.balls.iter().find(|b| b.tier == 0).copied().unwrap();
        assert!(seed.ovx > 0.0 || seed.ox > 0.0, "pushed away from the meld");
        tick(&mut r, 1.0);
        let seed = r.balls.iter().find(|b| b.tier == 0).copied().unwrap();
        assert_eq!((seed.ox, seed.oy), (0.0, 0.0), "and back");
    }

    #[test]
    fn the_vessel_shakes_only_from_citron_up_or_in_a_chain() {
        let mut r = run();
        r.place(1, 100.0, H - r.r(1));
        r.place(1, 100.0 + 2.0 * r.r(1), H - r.r(1));
        r.step(0.016);
        assert_eq!(r.shake, 0.0, "Apricot alone does not shake it");
        let mut r = run();
        r.place(2, 100.0, H - r.r(2));
        r.place(2, 100.0 + 2.0 * r.r(2), H - r.r(2));
        r.step(0.016);
        assert!(r.shake > 0.0, "Citron does");
    }

    #[test]
    fn the_record_is_kept() {
        let mut r = Run::new(W, H, 3, 10, 0);
        let y = H - r.r(4);
        r.place(4, 100.0, y);
        r.place(4, 100.0 + 2.0 * r.r(4), y);
        r.step(0.016);
        assert!(r.record_changed);
        assert_eq!(r.best, points(5));
        assert_eq!(r.best_tier, 5);
    }
}
