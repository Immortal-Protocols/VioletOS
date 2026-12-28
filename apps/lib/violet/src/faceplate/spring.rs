//! The closed-form spring of the design (src/motion/spring.js › springAt): position, size,
//! rotation and scale move on it, start from where they are with the speed they have, and
//! can be caught mid-flight. It does not depend on the frame rate.
//!
//! **It sets off from nothing, and it comes to rest** (version 25; the owner, 28 December: "often the settling on them is too harsh and not really smooth. smooth doesn't mean longer or less easing it
//! means more precise and adjusted easing curves"). A spring pushes hardest in its very first picture: a third of its top speed was there at once. Here the push itself needs a moment to build up,
//! a third pole beside the spring's two (`LAW`), and the spring is stiffer by so much that nine tenths of the way are done at the very moment they were before: 8 % of the top speed in the first
//! picture, not 34, and nothing takes longer. Taken up on its way it keeps its speed and its push, so a turn has no corner either. At the other end a spring creeps: its last pixels came in single
//! steps with pauses between, or, since 27 December, at an even pace that stopped dead (up to 46 % of the top speed on a way of 20 points). Now, from where a steady braking is there sooner than
//! the law's own tail (`NEAR`), it brakes steadily, and stands with next to no speed left (`ENDS`). Canvas 900 has both beside each other.
use super::tokens::Spring;
use std::time::Instant;

/// A spring by its response (seconds) and damping ratio, like the named ones of tokens.rs.
pub const fn spring(response: f32, damping_ratio: f32) -> Spring {
    Spring { response, damping_ratio, stiffness: 0.0, damping: 0.0 }
}

/// So much stiffer than its two poles alone a spring with a third one is, to have nine tenths of its way behind it at the same moment (5.322 / 3.890: where 1 - e^-x (1 + x + x²/2) and
/// 1 - e^-x (1 + x) are at 0.9); and one that swings.
pub const LAW: f32 = 1.368;
pub const LAW_SWINGS: f32 = 1.28;
/// A spring this short (s) answers a touch: a key that goes down, a finger that is followed. That is there at once, or it is felt as late; it keeps its two poles.
const QUICK: f32 = 0.2;
/// So near to its place (points) a movement brakes steadily; and where nobody says how long a point is, this share of the way, or so many times what counts as being there.
const NEAR: f32 = 2.5;
const NEAR_WAY: f32 = 0.006;
const NEAR_PRECISION: f32 = 20.0;
/// And it is there with a pixel in every picture or with this share of its top speed, whichever is less: with no speed at all the very last pixel would come after a pause, which is seen
/// ("before settling, icons and text shift position"), and with more than this it stops dead.
const ENDS: f32 = 0.06;
/// What `evenly` is told is a pace of so many points a second.
const PACE: f32 = 30.0;

#[derive(Clone, Copy, Default, Debug)]
pub struct Motion {
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
    /// How hard it is pushed now (units a second, a second).
    push: f32,
    /// The speed its last step left it with: another one is a hand's. And a hand threw it: it has its speed from the beginning, and goes on by the spring's two poles, which never pass its place.
    own: f32,
    thrown: bool,
    /// The fastest it has been since it was sent there.
    top: f32,
    /// It brakes steadily, so hard, down to that pace, for the place it is told here.
    brakes: Option<(f32, f32, f32)>,
    at: Option<Instant>,
}

impl Motion {
    pub fn at(value: f32) -> Self {
        Self { value, target: value, ..Self::default() }
    }

    /// Stand still at a value.
    pub fn set(&mut self, value: f32) {
        *self = Self::at(value);
    }

    /// Go to a target from where it is, with a velocity in units a second, from the frame
    /// being drawn (`frame::time`: it is advanced on the same clock).
    pub fn to(&mut self, target: f32, velocity: f32) {
        self.target = target;
        self.thrown = velocity != self.velocity;
        self.top = 0.0;
        self.velocity = velocity;
        self.at = Some(crate::frame::time());
    }

    /// The same, and it is let go of rather than thrown: it goes on as fast as that, and what pulls it to its place only builds up from there.
    pub fn lets_go(&mut self, target: f32, velocity: f32) {
        *self = Self { value: self.value, target, velocity, own: velocity, at: Some(crate::frame::time()), ..Self::default() };
    }

    /// Go to a target, keeping the velocity it has.
    pub fn aim(&mut self, target: f32) {
        if self.target != target || self.at.is_none() {
            let velocity = self.velocity;
            self.to(target, velocity);
        }
    }

    /// The same, from the moment `now` on: for something that is stepped by a clock it is given.
    pub fn aim_at(&mut self, target: f32, now: Instant) {
        if self.target != target {
            self.target = target;
            (self.thrown, self.top) = (false, 0.0);
            self.at = Some(self.at.unwrap_or(now));
        }
    }

    pub fn moving(&self) -> bool {
        self.at.is_some()
    }

    /// Where it is `dt` seconds on.
    pub fn step(&mut self, dt: f32, preset: &Spring, precision: f32) {
        self.goes(dt, preset, precision, precision * NEAR_PRECISION, 0.0);
    }

    /// The same by the spring's own two poles: for what a finger pushes and throws, and swings by its weight (slider.rs).
    pub fn step_loose(&mut self, dt: f32, preset: &Spring, precision: f32) {
        self.brakes = None;
        let w = std::f32::consts::TAU / preset.response;
        let d = self.value - self.target;
        let a = w * preset.damping_ratio;
        let decay = (-a * dt).exp();
        let (x, v) = if preset.damping_ratio < 1. {
            let b = w * (1. - preset.damping_ratio.powi(2)).sqrt();
            let coeff = (self.velocity + a * d) / b;
            let (s, c) = (b * dt).sin_cos();
            (d * c + coeff * s, (coeff * b - a * d) * c - (a * coeff + d * b) * s)
        } else {
            let coeff = self.velocity + w * d;
            (d + coeff * dt, coeff - w * (d + coeff * dt))
        };
        self.value = self.target + x * decay;
        self.velocity = v * decay;
        // (so that it goes on from this if it is sent elsewhere)
        (self.own, self.push) = (self.velocity, -w * w * x * decay - 2. * a * self.velocity);
        if (self.value - self.target).abs() < precision && self.velocity.abs() < precision * 10. {
            self.set(self.target);
        }
    }

    fn goes(&mut self, dt: f32, preset: &Spring, precision: f32, near: f32, point: f32) {
        if let Some((hard, least, _)) = self.brakes.filter(|b| b.2 == self.target) {
            let (pace, left, way) = (self.velocity.abs(), self.target - self.value, self.velocity.signum());
            // (so long it still brakes, and goes on at its last pace after that)
            let slows = if hard > 0.0 { ((pace - least) / hard).clamp(0.0, dt) } else { 0.0 };
            let goes = (pace - hard * slows / 2.0) * slows + least * (dt - slows);
            if left * self.velocity <= 0.0 || goes >= left.abs() || pace <= hard * dt && least <= 0.0 {
                return self.set(self.target);
            }
            self.value += way * goes;
            self.velocity = way * (pace - hard * slows);
            self.own = self.velocity;
            return;
        }
        self.brakes = None;
        self.thrown |= self.velocity != self.own;
        if preset.response <= QUICK || self.thrown {
            self.step_loose(dt, preset, precision);
            return self.may_brake(near, point, preset);
        }
        let swings = preset.damping_ratio < 1.;
        let w = std::f32::consts::TAU / preset.response * if swings { LAW_SWINGS } else { LAW };
        let (d, v, a) = (self.value - self.target, self.velocity, self.push);
        let decay = (-w * dt).exp();
        let (x, speed, push) = if swings {
            // one pole at w, two that swing about it
            let (near, turn) = (w * preset.damping_ratio, w * (1. - preset.damping_ratio.powi(2)).sqrt());
            let p = (a + 2. * near * v + w * w * d) / ((w - near).powi(2) + turn * turn);
            let q = d - p;
            let r = (v + w * p + near * q) / turn;
            let (sin, cos) = (turn * dt).sin_cos();
            let soft = (-near * dt).exp();
            let (y, y1) = (soft * (q * cos + r * sin), soft * ((r * turn - near * q) * cos - (q * turn + near * r) * sin));
            // (what swings alone: y'' = -2 near y' - w² y)
            let p = p * decay;
            (p + y, y1 - w * p, w * w * p - 2. * near * y1 - w * w * y)
        } else {
            let (b, c) = (v + w * d, (a + 2. * w * v + w * w * d) / 2.);
            let (at, slope) = (d + b * dt + c * dt * dt, b + 2. * c * dt);
            (at * decay, (slope - w * at) * decay, (2. * c - 2. * w * slope + w * w * at) * decay)
        };
        (self.value, self.velocity, self.push) = (self.target + x, speed, push);
        if x.abs() < precision && speed.abs() < precision * 10. {
            return self.set(self.target);
        }
        self.own = speed;
        self.may_brake(near, point, preset);
    }

    /// Near its place, and on its way there, it brakes steadily from here on.
    fn may_brake(&mut self, near: f32, point: f32, preset: &Spring) {
        let (left, pace) = (self.target - self.value, self.velocity.abs());
        self.top = self.top.max(pace);
        if preset.damping_ratio >= 1. && left.abs() <= near && left * self.velocity > 0.0 && pace > near {
            // (what is drawn between the pixels, and a light, has no pixel to wait for)
            let least = if point > 0.0 { (ENDS * self.top).min(point * PACE).min(pace) } else { 0.0 };
            let hard = (pace * pace - least * least) / (2. * left.abs());
            // (its push is that of the brakes: sent on by a place that goes on itself, it has no corner there)
            (self.brakes, self.push) = (Some((hard, least, self.target)), -hard * self.velocity.signum());
        }
    }

    pub fn advance(&mut self, now: Instant, preset: &Spring, precision: f32) {
        let Some(last) = self.at else { return };
        let dt = now.saturating_duration_since(last).as_secs_f32();
        self.at = Some(now);
        self.step(dt, preset, precision);
    }
    /// The same for something that is carried by whole pixels and says how long a point is: `pace` is 30 of them a second in its units. (It came to its place at that pace once, and stopped
    /// dead: see above. What it says is where it begins to brake.)
    pub fn advance_evenly(&mut self, now: Instant, preset: &Spring, pace: f32) {
        let Some(last) = self.at else { return };
        self.at = Some(now);
        self.step_evenly(now.saturating_duration_since(last).as_secs_f32(), preset, pace);
    }
    /// The same for whoever counts the time itself.
    pub fn step_evenly(&mut self, dt: f32, preset: &Spring, pace: f32) {
        // (sent away and back before a picture was drawn: it stands where it is to be, and nothing would ever end that)
        if self.value == self.target && self.velocity == 0.0 {
            return self.set(self.target);
        }
        let point = pace / PACE;
        self.goes(dt, preset, point * 0.02, point * NEAR, point);
    }
}

/// The one movement of everything that opens or closes: a page from the right, a sheet, a menu,
/// the keyboard, search, a notice, the agent's strip and screen. Round 27 made it the
/// exponential 1 − e^(−t / tau), full speed at the first frame; on the phone the owner found
/// every movement "less smooth ... worse easing" with it (3 December), so here it is again
/// what it was before that round: a critically damped spring of 0.35 s opening (0.32 s
/// closing) that starts from rest, or from the hand's speed when a hand threw it. It never
/// passes its place and it has no bounce. A hand faster than the spring could take without
/// passing its place shortens the response for that one movement (as the design's glideTo
/// shortens tau, never under `glide::LEAST`), so it sets off at the hand's speed and decays
/// exponentially into its place. Sent back the other way mid-flight it keeps the speed it has,
/// carries on a little, turns and comes back, still without passing its new place. A key
/// going down, a thing carried and let go, and the power key's bar keep their own springs.
#[derive(Clone, Copy, Default, Debug)]
pub struct Glide {
    pub value: f32,
    pub target: f32,
    /// where it stood, less the target, and its speed, when it set off
    d: f32,
    v0: f32,
    /// how hard it was pushed as it set off
    a0: f32,
    /// the spring's angular frequency, 2π / response (or shorter, for a fast hand)
    w: f32,
    /// the farthest it gets from its place on this movement (|d|, or more when it set off
    /// going the other way), and the side of its place it stays on (+1 or −1)
    reach: f32,
    side: f32,
    at: Option<Instant>,
    /// It is over here, wherever it was aimed (`leave`).
    ends: Option<f32>,
    /// It sets off from rest, and nobody has seen it on its way yet: it counts from its first picture on (`frame::sets_off`).
    unseen: bool,
    /// It is carried by whole pixels, and 30 points a second are so much in its units (`evenly`); since when it brakes steadily, how much was left then, how fast it was, and how fast it is as it gets there.
    least: f32,
    brakes: Option<(Instant, f32, f32, f32)>,
}

/// What leaves the glass is aimed this share of the glass past its edge.
const PAST: f32 = 0.16;

/// So much of its spring's own pace (w times the way) a hand may give a movement without its passing its place.
const HAND: f32 = 0.55;

/// The response of the glide, seconds: opening and closing (the design's interactions.glide, the
/// owner's choice on the phone, 3 December).
pub const GLIDE_OPEN: f32 = super::interactions::glide::OPEN.response;
pub const GLIDE_CLOSE: f32 = super::interactions::glide::CLOSE.response;

/// The tau a hand's throw would give round 27's exponential (kept for callers that time
/// something else by it): the base `tau`, shortened when the hand is faster than the curve
/// begins, never under `glide::LEAST`.
pub fn glide_tau(way: f32, speed: f32, tau: f32) -> f32 {
    let least = super::tokens::glide::LEAST;
    let way = way.abs();
    if way <= f32::EPSILON || speed <= 0.0 || speed <= way / tau {
        return tau;
    }
    (way / speed).clamp(least, tau)
}

impl Glide {
    pub fn at(value: f32) -> Self {
        Self {
            value,
            target: value,
            d: 0.0,
            v0: 0.0,
            a0: 0.0,
            w: std::f32::consts::TAU / GLIDE_OPEN * LAW,
            reach: 0.0,
            side: 1.0,
            at: None,
            ends: None,
            unseen: false,
            least: 0.0,
            brakes: None,
        }
    }
    /// For what is carried by whole pixels: 30 points a second are so much in its units, so it knows how long a point is, and brakes for its place as soon as it is near (`NEAR`).
    pub fn evenly(mut self, least: f32) -> Self {
        self.least = least;
        self
    }

    /// Stand still at a value.
    pub fn set(&mut self, value: f32) {
        *self = Self { least: self.least, ..Self::at(value) };
    }

    /// Glide to `target` from where it is now, opening or closing; `speed` the hand's in units
    /// a second (signed; 0 when nothing threw it). Caught mid-way it goes on from where it is
    /// with the speed it has (or the hand's, if that is faster toward the target), even when
    /// that speed points away from the new target. A hand's speed away from the target is not
    /// taken here: a part a finger let go goes on `release`.
    pub fn to(&mut self, target: f32, opening: bool, speed: f32, now: Instant) {
        self.advance(now);
        let own = (self.speed_now(now), self.push_now(now));
        self.go(target, opening, speed, own, now);
    }

    /// Let go by a hand at `speed` (units a second, signed) and sent to `target`, as a page or a
    /// sheet is when the finger lifts: it sets off at the hand's speed whichever way that goes,
    /// so there is no stopped frame and no jump in speed at the release. Toward its place it is
    /// `to` (a hand faster than the spring takes shortens the response); away from it (iOS: a
    /// cancelled swipe back goes on with the hand) the hand's speed becomes its own, and it
    /// carries on, turns and comes back without passing its place. With no hand (0) it keeps
    /// the speed it has. (It was home/pull.rs's `glide_to`, 9 Dec: Settings' pages, the Store's
    /// page and sheet, Maps' tray and Music's player stopped dead when let go moving away.)
    pub fn release(&mut self, target: f32, opening: bool, speed: f32, now: Instant) {
        self.advance(now);
        let d = self.value - target;
        if speed != 0.0 && (d.abs() <= f32::EPSILON || speed.signum() == d.signum()) {
            self.go(target, opening, 0.0, (speed, 0.0), now);
        } else {
            let own = (self.speed_now(now), self.push_now(now));
            self.go(target, opening, speed, own, now);
        }
    }

    /// Off the glass, whose edge is at `edge`: the hand's speed as with `release`, on the same movement, but aimed past the edge, so it goes
    /// over it at a pace and is over there. (It was aimed at the edge itself: the last of a page stayed on the glass for a third of a second,
    /// slower and slower. 26 December, the owner, of swiping a page back: "feels really heavy".)
    pub fn leave(&mut self, edge: f32, speed: f32, now: Instant) {
        self.release(edge * (1.0 + PAST), false, speed, now);
        self.ends = Some(edge);
    }

    /// Set off for `target` from where it is, with `now_speed` its own speed (kept whichever way
    /// it goes) and `speed` a hand's (taken only toward the target).
    fn go(&mut self, target: f32, opening: bool, speed: f32, (now_speed, now_push): (f32, f32), now: Instant) {
        let d = self.value - target;
        if d.abs() <= f32::EPSILON && now_speed.abs() <= f32::EPSILON {
            self.set(target);
            return;
        }
        let mut w = std::f32::consts::TAU / if opening { GLIDE_OPEN } else { GLIDE_CLOSE } * LAW;
        let way = d.abs();
        let mut push = now_push;
        // (an f32 hair from its place counts as at it: the side it stays on is then the one its
        // speed carries it to, never the hair's, which would hold it still while it moves)
        let d = if way <= f32::EPSILON { 0.0 } else { d };
        let v0 = if way <= f32::EPSILON {
            // already at its place but moving: it carries on, turns and comes back
            now_speed
        } else {
            // +1 when a positive speed goes toward the target
            let toward = if d < 0.0 { 1.0 } else { -1.0 };
            let (hand, own) = (speed * toward, now_speed * toward);
            // a hand helps only toward the target; its own speed is kept either way
            let mut along = if hand > 0.0 { hand.max(own) } else { own };
            // (nothing but a hand: it does not push)
            if along > own {
                push = 0.0;
            }
            if along > HAND * w * way {
                // faster than the spring takes without passing its place: shorten the response
                // for this movement so the curve begins at that speed, with the design's floor
                // (glideTo: ω ≤ 1 / interactions.glide.least)
                w = (along / (HAND * way)).min(1.0 / (HAND * super::interactions::glide::LEAST)).max(w);
                along = along.min(HAND * w * way);
                push = 0.0;
            }
            along * toward
        };
        (self.d, self.v0, self.a0, self.w) = (d, v0, push, w);
        self.side = if d > 0.0 || (d == 0.0 && v0 > 0.0) { 1.0 } else { -1.0 };
        // a speed (or a push) away from the place carries it out to a peak before it turns: where
        // its speed is nought, in the frame where x keeps the sign of `side`
        // x'(t) = (v + (2c - w b) t - w c t²)·e^(−w·t), with x(t) = (|d| + b·t + c·t²)·e^(−w·t)
        let (v, a) = (v0 * self.side, push * self.side);
        let (b, c) = (v + w * way, (a + 2.0 * w * v + w * w * way) / 2.0);
        let (p, q, r) = (-w * c, 2.0 * c - w * b, v);
        let root = (q * q - 4.0 * p * r).max(0.0).sqrt();
        self.reach = [(-q + root) / (2.0 * p), (-q - root) / (2.0 * p)].into_iter().filter(|t| t.is_finite() && *t > 0.0).map(|t| (way + b * t + c * t * t) * (-w * t).exp()).fold(way, f32::max);
        self.target = target;
        self.at = Some(now);
        (self.ends, self.brakes) = (None, None);
        self.unseen = v0 == 0.0;
    }

    /// Its speed at `now`, units a second.
    pub fn speed_now(&self, now: Instant) -> f32 {
        let Some(t0) = self.at else { return 0.0 };
        self.speed_at(now.saturating_duration_since(t0).as_secs_f32())
    }

    /// Its speed now (at the frame being drawn), units a second.
    pub fn velocity(&self) -> f32 {
        let Some(t0) = self.at else { return 0.0 };
        let t = crate::frame::time().saturating_duration_since(t0).as_secs_f32();
        self.speed_at(t)
    }

    fn speed_at(&self, t: f32) -> f32 {
        if let (Some((since, left, pace, least)), Some(from)) = (self.brakes, self.at) {
            let t = (t - since.saturating_duration_since(from).as_secs_f32()).max(0.0);
            return -self.side * (pace - (pace * pace - least * least) / (2.0 * left) * t).max(least);
        }
        let (b, c) = self.law();
        (b + 2.0 * c * t - self.w * (self.d + b * t + c * t * t)) * (-self.w * t).exp()
    }
    /// How hard it is pushed at `now`.
    fn push_now(&self, now: Instant) -> f32 {
        let Some(from) = self.at.filter(|_| self.brakes.is_none()) else { return 0.0 };
        let (t, w, (b, c)) = (now.saturating_duration_since(from).as_secs_f32(), self.w, self.law());
        (2.0 * c - 2.0 * w * (b + 2.0 * c * t) + w * w * (self.d + b * t + c * t * t)) * (-w * t).exp()
    }
    /// x(t) = (d + b·t + c·t²)·e^(−w·t): b and c.
    fn law(&self) -> (f32, f32) {
        let (w, d, v0) = (self.w, self.d, self.v0);
        (v0 + w * d, (self.a0 + 2.0 * w * v0 + w * w * d) / 2.0)
    }

    pub fn moving(&self) -> bool {
        self.at.is_some()
    }

    /// Where it is at `now`; it comes to rest once less than half a thousandth of its way is
    /// left and it has all but stopped, whatever the unit, so the end is never a jump.
    pub fn advance(&mut self, now: Instant) -> f32 {
        let Some(mut t0) = self.at else { return self.value };
        if self.unseen && now > t0 {
            self.unseen = false;
            t0 = crate::frame::sets_off(t0, now);
            self.at = Some(t0);
        }
        if let Some((since, left, pace, least)) = self.brakes {
            // (all of what is left it brakes, and has its last pace as it gets there)
            let (t, whole) = (now.saturating_duration_since(since).as_secs_f32(), 2.0 * left / (pace + least));
            if t < whole {
                self.value = self.target + self.side * (left - (pace - (pace - least) / whole * t / 2.0) * t);
            } else {
                self.set(self.target);
            }
            return self.value;
        }
        let t = now.saturating_duration_since(t0).as_secs_f32();
        let (w, d, (b, c)) = (self.w, self.d, self.law());
        let x = (d + b * t + c * t * t) * (-w * t).exp();
        // (never past its place, nor farther out than its peak: an f32 ulp of the closed
        // form in the first microseconds would otherwise be)
        let x = self.side * (x * self.side).clamp(0.0, self.reach);
        self.value = self.target + x;
        if let Some(edge) = self.ends.filter(|e| self.value >= *e) {
            self.set(edge);
            return edge;
        }
        // (near its place it brakes for it)
        let pace = self.speed_at(t) * -self.side;
        let near = if self.least > 0.0 { self.least / PACE * NEAR } else { self.reach * NEAR_WAY };
        if self.ends.is_none() && x != 0.0 && x.abs() <= near && pace > near && t * w > 1.0 {
            // (0.271: the top speed of such a movement, over its way and its spring)
            let least = (ENDS * 0.271 * w * self.reach).min(if self.least > 0.0 { self.least } else { f32::MAX }).min(pace);
            self.brakes = Some((now, x.abs(), pace, least));
            return self.value;
        }
        let way = self.reach.max(1e-6);
        if x.abs() < 0.0005 * way && self.speed_at(t).abs() < 0.01 * way * w {
            self.set(self.target);
        }
        self.value
    }
}

/// The release speed of a finger, as gesture.js's Tracker: the samples of the last
/// `gesture::VELOCITY_WINDOW` ms (always at least two), stamped with the touch's own time
/// (`scroll::stamp(e.t_us, now)`, microseconds), and the speed is (last − first) / time
/// between them. It keeps a fixed number of samples and never allocates.
///
/// (9 Dec) It also keeps what iOS keeps of a swipe to decide on it (faceplate os/pane.js ›
/// backStats; `back::release` reads it): the last samples along x with the speed at each, and
/// the slowest the finger went since it got going, for the swipe back's flick.
#[derive(Clone, Copy, Debug, Default)]
pub struct Tracker {
    s: [(u64, f32, f32); 32],
    first: usize,
    len: usize,
    /// (time µs, x, speed along x) of the last `HIST` samples that moved, oldest first in the ring
    hist: [(u64, f32, f32); HIST],
    hist_first: usize,
    hist_len: usize,
    /// when the finger came down (µs), and the slowest mean speed along x (of the last three
    /// samples) since `GOING` after that; None until then
    began: u64,
    slowest: Option<f32>,
}

/// How many samples along x a Tracker keeps for the swipe back's decision.
pub const HIST: usize = 8;
/// After touch-down, how long (µs) before the speed counts for the flick (the speed of the first
/// samples is still being found; iOS recognises its swipe about this far in).
const GOING: u64 = 40_000;
/// The span (µs) a sample's own speed is measured over (interactions::swipe_back::RECENT).
const RECENT: u64 = (super::interactions::swipe_back::RECENT * 1e6) as u64;

/// A finger that has said nothing for so long rests (µs).
pub const RESTS: u64 = 26_000;

/// Where a finger was at `t_us`, the touches' own time, by the `n` last touches there were of it, the oldest first: when each was, and where.
///
/// The glass says where a finger is some 120 times a second and shows sixty pictures, and the two do not run in step: a picture that takes the
/// last touch there is has two of them more than the one before it, or one, or three. What follows the finger then goes on by half as much or
/// by twice as much from one picture to the next, though every one of them is on time. ("Swiping back is still not butter", the owner,
/// 27 December.) So a picture asks where the finger was at its own moment (`back::LOOKS_BACK` before it): between two touches it was on the
/// straight line between them; after the last one it went on as it had, for a few milliseconds; and one that has said nothing for longer rests
/// where it was last.
pub fn was_at(n: usize, touch: impl Fn(usize) -> (u64, f32, f32), t_us: u64) -> Option<(f32, f32)> {
    /// So long after its last touch a finger is taken to go on (µs).
    const GOES_ON: u64 = 12_000;
    let last = (n > 0).then(|| touch(n - 1))?;
    if t_us >= last.0 {
        let since = t_us - last.0;
        let Some(was) = (n > 1 && since < RESTS).then(|| touch(n - 2)) else { return Some((last.1, last.2)) };
        let apart = last.0.saturating_sub(was.0);
        if !(2_000..=30_000).contains(&apart) {
            return Some((last.1, last.2));
        }
        let on = since.min(GOES_ON).min(apart) as f32 * ((RESTS - since) as f32 / (RESTS - GOES_ON) as f32).min(1.0) / apart as f32;
        return Some((last.1 + (last.1 - was.1) * on, last.2 + (last.2 - was.2) * on));
    }
    let after = (1..n).find(|&i| touch(i).0 > t_us).unwrap_or(0);
    let (a, b) = (touch(after.saturating_sub(1)), touch(after));
    let k = if b.0 > a.0 { (t_us.saturating_sub(a.0) as f32 / (b.0 - a.0) as f32).min(1.0) } else { 0.0 };
    Some((a.1 + (b.1 - a.1) * k, a.2 + (b.2 - a.2) * k))
}

impl Tracker {
    /// Start over at a touch-down.
    pub fn start(&mut self, t_us: u64, x: f32, y: f32) {
        self.first = 0;
        self.len = 0;
        self.add(t_us, x, y);
    }

    pub fn clear(&mut self) {
        self.len = 0;
    }

    pub fn add(&mut self, t_us: u64, x: f32, y: f32) {
        if self.len == 0 {
            self.hist_len = 0;
            self.hist_first = 0;
            self.began = t_us;
            self.slowest = None;
        }
        self.add_sample(t_us, x, y);
        self.note(t_us, x);
    }

    /// The samples along x as iOS counts them (UIKit _updateStatistics): one that did not move,
    /// or came within a millisecond of the last, is not counted; nor is the first, whose speed
    /// is not yet known.
    fn note(&mut self, t_us: u64, x: f32) {
        if self.len < 3 {
            return;
        }
        if self.hist_len > 0 {
            let (lt, lx, _) = self.hist[(self.hist_first + self.hist_len - 1) % HIST];
            if x == lx || t_us.saturating_sub(lt) < (super::interactions::swipe_back::GAP * 1e6) as u64 {
                return;
            }
        }
        // the speed at this sample over the last `RECENT` (at least the sample before): what
        // UIKit's pan reports at each touch, near the finger's speed of the moment, where the
        // velocity window's 100 ms would still remember a run the finger has ended
        let v = match (0..self.hist_len).map(|i| self.hist[(self.hist_first + i) % HIST]).find(|h| t_us.saturating_sub(h.0) <= RECENT).or_else(|| (self.hist_len > 0).then(|| self.hist[(self.hist_first + self.hist_len - 1) % HIST])) {
            Some((pt, px, _)) if t_us > pt => (x - px) / (t_us - pt) as f32 * 1e6,
            _ => self.velocity().0,
        };
        if self.hist_len == HIST {
            self.hist_first = (self.hist_first + 1) % HIST;
            self.hist_len -= 1;
        }
        self.hist[(self.hist_first + self.hist_len) % HIST] = (t_us, x, v);
        self.hist_len += 1;
        if t_us.saturating_sub(self.began) >= GOING {
            let n = self.hist_len.min(3);
            let mean = (0..n).map(|i| self.hist[(self.hist_first + self.hist_len - 1 - i) % HIST].2).sum::<f32>() / n as f32;
            self.slowest = Some(self.slowest.map_or(mean.abs(), |s| s.min(mean.abs())));
        }
    }

    /// The counted samples along x, oldest first: (time µs, x, speed along x).
    pub fn history(&self) -> impl Iterator<Item = (u64, f32, f32)> + '_ {
        (0..self.hist_len).map(move |i| self.hist[(self.hist_first + i) % HIST])
    }

    /// The slowest mean speed along x since the finger got going (None before then).
    pub fn slowest(&self) -> Option<f32> {
        self.slowest
    }

    fn add_sample(&mut self, t_us: u64, x: f32, y: f32) {
        const N: usize = 32;
        let window = (super::tokens::gesture::VELOCITY_WINDOW * 1000.0) as u64;
        if self.len == N {
            self.first = (self.first + 1) % N;
            self.len -= 1;
        }
        self.s[(self.first + self.len) % N] = (t_us, x, y);
        self.len += 1;
        while self.len > 2 && t_us.saturating_sub(self.s[self.first].0) > window {
            self.first = (self.first + 1) % N;
            self.len -= 1;
        }
    }

    /// Where the finger was at `t_us`, the touches' own time (`was_at`).
    pub fn at(&self, t_us: u64) -> Option<(f32, f32)> {
        was_at(self.len, |i| self.s[(self.first + i) % self.s.len()], t_us)
    }

    /// How fast the finger goes along x as it lifts (units a second): for what is decided then.
    ///
    /// The glass tells where a finger is in half points, and up to a millisecond early or late. So from one touch to the next its speed jumps by a tenth of the screen a second and more. A
    /// straight line through the last 45 ms of touches does not jump. A finger that has gone nowhere for 50 ms before it lifted rests (the glass may say nothing as long as it does).
    /// None: too few touches to say.
    pub fn lifts_at(&self) -> Option<f32> {
        const LINE: u64 = 45_000;
        const RESTED: u64 = 50_000;
        /// Two touches alone make a line when they are so far apart.
        const APART: f64 = 0.012;
        let s = |i: usize| self.s[(self.first + i) % self.s.len()];
        let end = self.len.checked_sub(1).map(s)?.0;
        // (where it lifts is told as where it was last: that is no touch that stood still)
        let Some(moved) = (1..self.len).rev().find(|&i| s(i).1 != s(i - 1).1) else { return (self.len > 2).then_some(0.0) };
        let at = s(moved).0;
        if end.saturating_sub(at) > RESTED || at.saturating_sub(s(moved - 1).0) > RESTED {
            return Some(0.0);
        }
        let from = at.saturating_sub(LINE);
        let all = || (0..=moved).map(s).filter(|q| q.0 >= from).map(|q| ((q.0 - from) as f64 / 1e6, f64::from(q.1)));
        let n = all().count();
        let long = all().map(|q| q.0).fold(f64::MIN, f64::max) - all().map(|q| q.0).fold(f64::MAX, f64::min);
        if n < 2 || n == 2 && long < APART {
            return None;
        }
        let (t, x) = all().fold((0.0, 0.0), |m, q| (m.0 + q.0 / n as f64, m.1 + q.1 / n as f64));
        let (over, under) = all().fold((0.0, 0.0), |m, q| (m.0 + (q.0 - t) * (q.1 - x), m.1 + (q.0 - t) * (q.0 - t)));
        (under > 0.0).then(|| (over / under) as f32)
    }

    /// The time of the last sample, microseconds.
    pub fn last(&self) -> Option<u64> {
        (self.len > 0).then(|| self.s[(self.first + self.len - 1) % self.s.len()].0)
    }

    /// (vx, vy) in units a second; 0 with fewer than two samples or no time between them.
    pub fn velocity(&self) -> (f32, f32) {
        if self.len < 2 {
            return (0.0, 0.0);
        }
        let a = self.s[self.first];
        let b = self.s[(self.first + self.len - 1) % self.s.len()];
        let dt = b.0.saturating_sub(a.0) as f32 / 1e6;
        if dt <= 0.0 {
            return (0.0, 0.0);
        }
        ((b.1 - a.1) / dt, (b.2 - a.2) / dt)
    }
}

/// `project` of the design: how far a released part travels before it stops.
pub fn project(velocity: f32, deceleration: f32) -> f32 {
    super::tokens::project(velocity, deceleration)
}

/// `rubberband(x, dim)` of the design: resistance past an edge.
pub fn rubberband(x: f32, dim: f32) -> f32 {
    let k = super::tokens::gesture::RUBBER_BAND;
    x * dim * k / (dim + k * x.abs())
}

pub fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A CSS cubic-bezier(x1, y1, x2, y2) at `t` (0 to 1): the curve's x solved by bisection.
pub fn bezier(c: [f32; 4], t: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    let bez = |s: f32, a: f32, b: f32| 3.0 * (1.0 - s) * (1.0 - s) * s * a + 3.0 * (1.0 - s) * s * s * b + s * s * s;
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if bez(mid, c[0], c[2]) < t { lo = mid } else { hi = mid }
    }
    bez((lo + hi) / 2.0, c[1], c[3])
}

/// The standard easing of the design, cubic-bezier(0.2, 0, 0, 1), for colour and opacity.
pub fn ease(t: f32) -> f32 {
    // (its ends exactly: nothing at the start, all at the end)
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    // solve the bezier's x(s) = t by bisection, then return y(s)
    let bez = |s: f32, a: f32, b: f32| 3.0 * (1.0 - s) * (1.0 - s) * s * a + 3.0 * (1.0 - s) * s * s * b + s * s * s;
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if bez(mid, 0.2, 0.0) < t { lo = mid } else { hi = mid }
    }
    bez((lo + hi) / 2.0, 0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faceplate::tokens::spring as named;

    /// How a movement sets off and settles, over a key's way, a menu's and a page's, 60 pictures a second: softly (the owner, 28 December: "often the settling on them is too harsh"), as soon as
    /// before at nine tenths of its way, and with no jolt: from the middle on its speed changes by less than an eighth of its top speed from one picture to the next, the last one included.
    #[test]
    fn it_sets_off_softly_and_settles_without_a_jolt() {
        for way in [12.0f32, 20.0, 60.0, 218.0, 360.0, 800.0] {
            let (mut m, mut was, mut speeds) = (Motion::at(0.0), 0.0, Vec::new());
            m.aim(way);
            let mut most = 0;
            while m.moving() && speeds.len() < 90 {
                m.step_evenly(1.0 / 60.0, &spring(0.35, 1.0), PACE);
                speeds.push(m.value - was);
                was = m.value;
                most += usize::from(was < 0.9 * way);
            }
            let top = speeds.iter().fold(0.0, |a: f32, b| b.max(a));
            let half = speeds.len() / 2;
            let ends: Vec<f32> = speeds[half..].iter().copied().chain([0.0]).collect();
            assert!(speeds[0] < 0.12 * top && ends.windows(2).all(|w| (w[1] - w[0]).abs() < 0.125 * top), "{way}: {speeds:?}");
            assert!((12..=14).contains(&most) && speeds.len() <= 33, "{way}: nine tenths after {most}, there after {}", speeds.len());
        }
    }

    /// Whatever it is told, it is there some time, and is a number: steps of any length, ways of any size, from any speed.
    #[test]
    fn it_always_comes_to_rest() {
        for preset in [spring(0.12, 1.0), spring(0.35, 1.0), spring(0.9, 1.0), spring(0.42, 1.1), spring(0.34, 0.62)] {
            for dt in [0.002, 1.0 / 60.0, 0.05] {
                for (way, speed) in [(1e-4, 0.0), (0.01, 0.0), (1.0, 0.0), (1.0, 30.0), (1.0, -4.0), (300.0, 0.0), (300.0, 2500.0), (0.0, 5.0)] {
                    for by_pixels in [false, true] {
                        let mut m = Motion::at(0.0);
                        m.to(way, speed);
                        let mut n = 0;
                        while m.moving() && n < 6000 {
                            if by_pixels { m.step_evenly(dt, &preset, PACE * (way / 100.0).max(1e-4)) } else { m.step(dt, &preset, (way / 1000.0).max(1e-4)) }
                            assert!(m.value.is_finite() && m.velocity.is_finite(), "{} {dt} {way} {speed}: {m:?}", preset.response);
                            n += 1;
                        }
                        assert!(!m.moving() && m.value == way && n as f32 * dt < 6.0, "{} {dt} {way} {speed}: {m:?} after {n}", preset.response);
                    }
                }
            }
        }
    }

    /// Carried by whole pixels it goes on in every picture until it is there: no pause, and no step longer than those before it. (By the spring alone the last pixels took ten pictures, most of them empty.)
    #[test]
    fn what_goes_by_whole_pixels_comes_to_rest_without_pauses() {
        use std::time::Duration;
        for (from, to, long) in [(0.0f32, 1.0f32, 104.0f32), (1.0, 0.0, 184.0), (0.0, 1.0, 70.0)] {
            let begin = crate::frame::time();
            let (mut m, mut at, mut steps) = (Motion::at(from), (from * long * 2.0).round(), Vec::new());
            m.aim_at(to, begin);
            for n in 1..90u64 {
                m.advance_evenly(begin + Duration::from_micros(16_667 * n), &spring(0.36, 1.0), 0.36);
                let now = (m.value * long * 2.0).round();
                steps.push((now - at).abs());
                at = now;
                if !m.moving() {
                    break;
                }
            }
            assert_eq!((m.value, m.velocity, at), (to, 0.0, to * long * 2.0));
            let most = steps.iter().position(|s| *s == steps.iter().fold(0.0, |a, b| b.max(a))).unwrap();
            assert!((20..27).contains(&steps.len()) && steps[most..steps.len() - 1].windows(2).all(|w| w[0] + w[1] >= 1.0) && steps[most..].windows(2).all(|w| w[1] <= w[0] + 1.0), "{long}: {steps:?}");
        }
        // turned round on its way it keeps its speed
        let begin = crate::frame::time();
        let mut m = Motion::at(0.0);
        m.aim_at(1.0, begin);
        (1..8u64).for_each(|n| m.advance_evenly(begin + Duration::from_micros(16_667 * n), &spring(0.36, 1.0), 0.36));
        let (value, speed) = (m.value, m.velocity);
        m.aim_at(0.0, begin + Duration::from_micros(16_667 * 7));
        m.advance_evenly(begin + Duration::from_micros(16_667 * 7 + 1000), &spring(0.36, 1.0), 0.36);
        assert!(m.value > value && (m.velocity - speed).abs() < 0.1 * speed + 0.4, "{value} {speed} then {} {}", m.value, m.velocity);
    }

    /// Sent elsewhere and back before a picture was drawn it is at rest with the next one. (It went on for ever: a page that waits for that draws itself for ever.)
    #[test]
    fn what_is_sent_to_where_it_stands_is_at_rest() {
        let begin = crate::frame::time();
        let mut m = Motion::at(1.0);
        m.aim_at(2.0, begin);
        m.aim_at(1.0, begin);
        assert!(m.moving());
        m.advance_evenly(begin + crate::frame::PERIOD, &spring(0.42, 1.0), 0.36);
        assert!(!m.moving() && m.value == 1.0);
    }

    /// A page from the right (720 device pixels), as it goes picture by picture: it slows down for its last pixels, never stands for two pictures before it is there, and stands with no speed left. Caught and turned round meanwhile it goes
    /// on from there; and a throw past its place is still a throw.
    #[test]
    fn a_page_comes_to_its_place_without_pauses() {
        use std::time::Duration;
        let picture = |begin: Instant, n: u64| begin + Duration::from_micros(16_667 * n);
        let begin = crate::frame::time();
        let run = |mut g: Glide, from: u64| {
            let (mut at, mut steps) = (g.value.round(), Vec::new());
            for n in from..from + 90 {
                g.advance(picture(begin, n));
                steps.push((g.value.round() - at).abs());
                at = g.value.round();
                if !g.moving() {
                    break;
                }
            }
            (g, steps)
        };
        let page = |least: f32| {
            let mut g = Glide::at(720.0).evenly(least);
            g.to(0.0, true, 0.0, begin);
            g
        };
        let ((there, mut steps), (_, by_itself)) = (run(page(60.0), 1), run(page(0.0), 1));
        // (in the last one it may be there already, by less than a pixel)
        steps.pop_if(|s| *s == 0.0);
        assert_eq!((there.value, there.speed_now(picture(begin, 99))), (0.0, 0.0));
        let last = &steps[steps.len() - 6..];
        assert!(last.iter().all(|s| *s <= 4.0) && last.windows(2).all(|w| w[0] + w[1] >= 1.0 && w[1] <= w[0] + 1.0) && steps.len() < by_itself.len(), "{steps:?} and by itself {by_itself:?}");
        // (it sets off softly, and gets faster from picture to picture)
        assert!(steps[0] <= 0.1 * steps.iter().fold(0.0, |a: f32, b| b.max(a)), "{steps:?}");
        assert!(by_itself.contains(&0.0) && steps[..steps.len() - 6] == by_itself[..steps.len() - 6], "until then it is the same movement");
        // turned round while it is on its last pixels
        let mut g = page(60.0);
        (1..steps.len() as u64 - 1).for_each(|n| drop(g.advance(picture(begin, n))));
        let (at, now) = (g.value, picture(begin, steps.len() as u64 - 1));
        assert!(g.moving() && at > 0.0 && g.speed_now(now) < 0.0);
        g.to(720.0, false, 0.0, now);
        g.advance(now + Duration::from_millis(1));
        assert!((g.value - at).abs() < 3.0, "{at} {}", g.value);
        // thrown past its place it comes back to it
        let mut m = Motion::at(0.0);
        m.to(1.0, 40.0);
        let (mut most, mut n) = (0.0f32, 0);
        while m.moving() && n < 200 {
            n += 1;
            m.step_evenly(0.016_667, &spring(0.36, 1.0), 0.083);
            most = most.max(m.value);
        }
        assert!(most > 1.2 && m.value == 1.0, "{most} {}", m.value);
    }

    #[test]
    fn a_critically_damped_spring_arrives_without_passing() {
        let mut m = Motion::at(0.0);
        m.to(1.0, 0.0);
        let mut most: f32 = 0.0;
        for _ in 0..120 {
            m.step(1.0 / 60.0, &named::MOVE, 0.0005);
            most = most.max(m.value);
        }
        assert!(most <= 1.0 && (m.value - 1.0).abs() < 0.001 && !m.moving());
    }

    #[test]
    fn snap_runs_past_once_and_the_step_size_does_not_matter() {
        let (mut a, mut b) = (Motion::at(0.0), Motion::at(0.0));
        a.to(1.0, 0.0);
        b.to(1.0, 0.0);
        for _ in 0..6 {
            a.step(0.02, &named::SNAP, 0.0);
        }
        for _ in 0..12 {
            b.step(0.01, &named::SNAP, 0.0);
        }
        assert!((a.value - b.value).abs() < 1e-4);
        let mut most: f32 = 0.0;
        for _ in 0..100 {
            a.step(0.01, &named::SNAP, 0.0);
            most = most.max(a.value);
        }
        assert!(most > 1.0 && most < 1.05);
    }

    /// A page that took 48 ms to draw was a fifth of the way in on the first picture that was seen of it: it sets off with that picture. One that a hand threw goes on in time, one that was
    /// drawn at once counts from the tap, and one that nobody saw for long is over.
    #[test]
    fn a_glide_from_rest_sets_off_with_its_first_picture() {
        use std::time::Duration;
        let (ms, frame) = (Duration::from_millis, crate::frame::PERIOD);
        let t0 = Instant::now() - ms(3_000);
        let first = |speed: f32, late: Duration| {
            let mut g = Glide::at(720.0);
            g.release(0.0, true, speed, t0);
            // (the frame that draws it asks as well, before anything is seen)
            assert_eq!(g.advance(t0), 720.0);
            (g.advance(t0 + late), g)
        };
        let (soon, _) = first(0.0, frame);
        assert!(soon > 680.0 && soon < 720.0, "{soon}");
        for late in [48, 88, 300] {
            let (x, mut g) = first(0.0, ms(late));
            assert!((x - soon).abs() < 0.1, "after {late} ms it is at {x}, not {soon}");
            // from there on it goes as ever, a frame's way in every frame
            let mut prompt = first(0.0, frame).1;
            for i in 1..12 {
                assert!((g.advance(t0 + ms(late) + frame * i) - prompt.advance(t0 + frame * (i + 1))).abs() < 0.1);
            }
        }
        assert!(first(0.0, ms(20)).0 < soon, "a little late is late");
        assert!(first(-3_000.0, ms(88)).0 < 420.0, "the hand's");
        assert_eq!(first(0.0, ms(2_000)).0, 0.0);
    }

    #[test]
    fn a_glide_eases_in_and_out_never_passes_and_ends_without_a_jump() {
        use std::time::Duration;
        let t0 = Instant::now();
        let mut g = Glide::at(0.0);
        g.to(100.0, true, 0.0, t0);
        // from rest it starts gently: a sixtieth of a second in, it has gone under a tenth
        let early = g.advance(t0 + Duration::from_millis(17));
        assert!(early > 0.0 && early < 10.0, "{early}");
        // half the way in about a fifth of the response, nearly all of it in one response
        assert!(g.advance(t0 + Duration::from_millis(350)) > 95.0);
        let mut g = Glide::at(0.0);
        g.to(100.0, true, 0.0, t0);
        let (mut most, mut last): (f32, f32) = (0.0, 0.0);
        for ms in (0..2000).step_by(8) {
            let v = g.advance(t0 + Duration::from_millis(ms));
            most = most.max(v);
            if !g.moving() {
                assert!(v - last < 0.2, "the end jumped {}", v - last);
                break;
            }
            last = v;
        }
        assert!(most <= 100.0 && !g.moving());
        // a hand faster than would carry it past is held: it still never passes its place
        let mut g = Glide::at(0.0);
        g.to(1.0, false, 1_000.0, t0);
        let mut most: f32 = 0.0;
        for ms in (0..1500).step_by(4) {
            most = most.max(g.advance(t0 + Duration::from_millis(ms)));
        }
        assert!(most <= 1.0 + 1e-4, "{most}");
        // ... and it ends without a jump there too
        let mut g = Glide::at(0.0);
        g.to(1.0, false, 1_000.0, t0);
        let mut last = 0.0;
        for ms in (0..1500).step_by(4) {
            let v = g.advance(t0 + Duration::from_millis(ms));
            if !g.moving() {
                assert!(v - last < 0.01, "the end jumped {}", v - last);
                break;
            }
            last = v;
        }
        assert!(!g.moving());
        assert_eq!(glide_tau(100.0, 500.0, 0.07), 0.07);
        assert!((glide_tau(100.0, 2000.0, 0.07) - 0.05).abs() < 1e-6);
    }

    #[test]
    fn a_fast_throw_sets_off_at_the_hands_speed_and_never_passes() {
        use std::time::Duration;
        let t0 = Instant::now();
        // drawn back to 300 of 360 and flicked home at 1400 a second: more than the spring's
        // w·|d| (19.6·60 = 1178) but under the design's floor (60 / 0.04 = 1500)
        let mut g = Glide::at(300.0);
        g.to(360.0, false, 1400.0, t0);
        assert!((g.speed_now(t0) - 1400.0).abs() < 1.0, "{}", g.speed_now(t0));
        let first = g.advance(t0 + Duration::from_micros(500)) - 300.0;
        assert!((first / 0.0005 - 1400.0).abs() < 20.0, "{}", first / 0.0005);
        let mut most: f32 = 0.0;
        for ms in 0..1500 {
            most = most.max(g.advance(t0 + Duration::from_millis(ms)));
        }
        assert!(most <= 360.0 + 1e-3 && !g.moving() && g.value == 360.0, "{most}");
        // faster than the floor allows, it sets off at the floor's speed (tau 0.04 s), no more
        let mut g = Glide::at(300.0);
        g.to(360.0, false, 4000.0, t0);
        assert!((g.speed_now(t0) - 60.0 / crate::faceplate::interactions::glide::LEAST).abs() < 1.0);
        // a hand slower than the spring's limit is kept as it is
        let mut g = Glide::at(0.0);
        g.to(360.0, true, 900.0, t0);
        assert!((g.speed_now(t0) - 900.0).abs() < 1e-3);
        // and from rest the 0.35 s spring is what it was
        let mut g = Glide::at(0.0);
        g.to(360.0, true, 0.0, t0);
        assert!((g.w - std::f32::consts::TAU / GLIDE_OPEN * LAW).abs() < 1e-3 && g.speed_now(t0) == 0.0);
    }

    /// What leaves the glass goes over its edge at a pace and is over there, however it was let go: no last sliver of it stays.
    #[test]
    fn what_leaves_is_gone_soon() {
        use std::time::Duration;
        for (from, speed) in [(0.0f32, 0.0f32), (0.0, 900.0), (180.0, 120.0), (300.0, 500.0), (300.0, -200.0), (340.0, 0.0), (120.0, 4000.0)] {
            let t0 = Instant::now();
            let mut g = Glide::at(from);
            g.leave(360.0, speed, t0);
            let (mut was, mut n, mut last) = (from, 0, 0.0);
            while g.moving() {
                n += 1;
                g.advance(t0 + Duration::from_micros(16_667 * n));
                (last, was) = (g.value - was, g.value);
                assert!(n < 40);
            }
            assert_eq!(g.value, 360.0, "{from} {speed}");
            assert!(n <= if speed < 0.0 { 20 } else { 16 }, "{from} at {speed}: {n} frames");
            assert!(last >= 0.0 && n > 1);
        }
    }

    #[test]
    fn sent_back_mid_flight_it_keeps_its_speed_turns_and_never_passes() {
        use std::time::Duration;
        let t0 = Instant::now();
        let mut g = Glide::at(0.0);
        g.to(100.0, true, 0.0, t0);
        let t1 = t0 + Duration::from_millis(100);
        let at = g.advance(t1);
        let before = g.speed_now(t1);
        assert!(before > 100.0, "{before}");
        g.to(0.0, false, 0.0, t1);
        // no hard stop: the speed it had is the speed it goes on with
        assert!((g.speed_now(t1) - before).abs() < 0.5, "{} {before}", g.speed_now(t1));
        let (mut most, mut least, mut last) = (at, at, at);
        for ms in 1..2000 {
            let v = g.advance(t1 + Duration::from_millis(ms));
            // no step bigger than a thousand a second allows in a millisecond
            assert!((v - last).abs() < 1.0, "jumped {} at {ms}", v - last);
            most = most.max(v);
            least = least.min(v);
            last = v;
            if !g.moving() {
                break;
            }
        }
        // it carried on a little past where it was sent back, turned, and came home to 0
        // without going under it
        assert!(most > at && most < 100.0, "{most} {at}");
        assert!(least >= 0.0 && g.value == 0.0 && !g.moving());
        // sent elsewhere while exactly at its new place but still moving, it does not stop dead
        let mut g = Glide::at(0.0);
        g.to(100.0, true, 0.0, t0);
        let v = g.advance(t1);
        let s = g.speed_now(t1);
        g.to(v, true, 0.0, t1);
        assert!((g.speed_now(t1) - s).abs() < 0.5);
        assert!(g.advance(t1 + Duration::from_millis(20)) > v);
        // ... nor when sent to a place a hair (under an f32 epsilon) ahead of where it is, on
        // the side its speed leaves behind
        let mut g = Glide::at(0.0);
        g.to(1.0, true, 0.0, t0);
        let t2 = t0 + Duration::from_millis(1);
        let v = g.advance(t2);
        let s = g.speed_now(t2);
        assert!(v > 0.0 && v < 1e-5 && s > 1e-3, "{v} {s}");
        g.to(v + 5e-8, true, 0.0, t2);
        assert!(g.advance(t2 + Duration::from_millis(20)) > v + 5e-8 + 1e-5, "it stood still");
    }

    /// (9 Dec) A page or a sheet a finger lets go: it sets off at the hand's speed whichever way
    /// that goes. Let go still moving away from its place, it goes on with the hand, turns and
    /// comes back (it stopped dead: `to` takes a hand only toward the target); no frame at 60 a
    /// second stands still until it rests, there is no jump in speed at the release, and it
    /// never passes its place.
    #[test]
    fn let_go_it_keeps_the_hands_speed_either_way_and_no_frame_stands_still() {
        use std::time::Duration;
        let t0 = Instant::now();
        // (from, the hand's speed, its place, opening): drawn back to 120 of 360 and let go still
        // going right, slowly and fast; a sheet let go going down when it goes back up; a
        // page leaving let go going left; toward its place; let go at its place but moving
        for (from, hand, place, opening) in [
            (120.0, 400.0, 0.0, true),
            (120.0, 2500.0, 0.0, true),
            (40.0, 300.0, 0.0, true),
            (300.0, -250.0, 360.0, false),
            (200.0, -900.0, 0.0, true),
            (0.0, 500.0, 0.0, true),
        ] {
            let mut g = Glide::at(from);
            g.release(place, opening, hand, t0);
            // the speed it sets off at is the hand's: no jump
            assert!((g.speed_now(t0) - hand).abs() < 1e-3 * hand.abs(), "{from} {hand}: {}", g.speed_now(t0));
            // and the first instant after it the hand's still (a tenth of a millisecond)
            let early = (g.advance(t0 + Duration::from_micros(100)) - from) / 1e-4;
            assert!((early - hand).abs() < 0.05 * hand.abs(), "{from} {hand}: {early}");
            let mut g = Glide::at(from);
            g.release(place, opening, hand, t0);
            let away = (from - place) * hand > 0.0 || from == place;
            let (mut last, mut peak) = (from, from);
            for k in 1..=120 {
                let v = g.advance(t0 + Duration::from_secs_f32(k as f32 / 60.0));
                if k == 1 {
                    // the first frame goes the way the hand went
                    assert!((v - from) * hand > 0.0, "{from} {hand}: the first frame went {}", v - from);
                }
                // never past its place
                assert!((v - place) * (from - place) >= 0.0 || from == place, "{from} {hand}: past its place at {v}");
                if from == place {
                    assert!((v - place) * hand >= 0.0, "{hand}: past its place at {v}");
                }
                if !g.moving() {
                    assert_eq!(v, place);
                    break;
                }
                assert!(v != last, "{from} {hand}: frame {k} stood still at {v}");
                if (v - place).abs() > (peak - place).abs() {
                    peak = v;
                }
                last = v;
            }
            assert!(!g.moving() && g.value == place, "{from} {hand}: it rests at its place");
            // moving away, it went further out than where it was let go before it turned
            assert_eq!(away, (peak - place).abs() > (from - place).abs(), "{from} {hand}: peak {peak}");
        }
        // `to` keeps its rule: a hand away from the target is not taken (what keeps its own
        // speed is a glide caught mid-way)
        let mut g = Glide::at(120.0);
        g.to(0.0, true, 400.0, t0);
        assert_eq!(g.speed_now(t0), 0.0);
    }

    #[test]
    fn the_rubber_band_and_the_easing_are_those_of_the_design() {
        assert!((rubberband(100.0, 260.0) - 100.0 * 260.0 * 0.55 / (260.0 + 55.0)).abs() < 1e-3);
        assert!(ease(0.0) < 1e-3 && (ease(1.0) - 1.0).abs() < 1e-3 && ease(0.5) > 0.8);
    }
}
