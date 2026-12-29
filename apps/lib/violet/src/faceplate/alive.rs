//! A small round key that answers the finger (version 18, 478): back, plus, close. (26 December, the owner: "some small buttons, like a back button inside the agent, can feel
//! slightly more alive, liquid".)
//!
//! It stays where it is. Under a finger it gives in a little, and light lies where it is touched; a finger that goes on pulls its rim along by a few points, the far side draws in
//! a little, and its sign leans that way. Let go, it is round again in a third of a second, without a swing. How far a rim can flow has an end (`most`), and it is reached before the
//! finger is a thumb's width away, so nothing ever hangs on a finger. (Keys that grew by four points on every side and swung, 323, were too much.) Wide keys give in as they did:
//! touch.rs; and so do the white ones, which stay white.
//!
//! ```ignore
//! // in the state of the application: alive: Alive<Hit>
//! alive.down(hit, x, y);  alive.moved(x, y);  alive.leave();  alive.up();   // a finger, points on the screen
//! let still_moves = alive.step(frame::time());                              // once a frame
//! let k = alive.of(&hit);                                                    // where the key is drawn
//! k.draw(cv, (cx, cy), 22.0, dark::KEY);                                     // its ground, 22 its radius
//! let (dx, dy) = k.sign();                                                   // and its sign stands so far beside its middle
//! ```
//! Whoever draws only what changes draws a box of `r + most(r)` round the middle again. For somebody who wants no movement `moved` is left out.
use super::spring::{spring, Motion};
use super::tokens::Spring;
use super::SCALE;
use crate::canvas::{Canvas, Rect};
use crate::Color;
use std::time::Instant;

/// Down, after the finger, and back.
const IN: Spring = spring(0.14, 1.0);
const FOLLOW: Spring = spring(0.10, 1.0);
const BACK: Spring = spring(0.34, 1.0);
/// A finger this far from where it came down (points) pulls as much as it can.
const REACH: f32 = 34.0;
/// Of a key with a radius of 22 points: so far its rim flows to the finger, so far the other side draws in, and so far all of it gives in under a finger that only presses.
const OUT: f32 = 6.6;
const FAR: f32 = 1.8;
const GIVES: f32 = 1.4;
const OF: f32 = 22.0;
/// How narrow the part of the rim is that flows.
const NARROW: f32 = 3.2;
/// So far its sign leans.
const LEANS: f32 = 2.2;
/// The light under the finger: how much of it, and how far it reaches.
const LIGHT: f32 = 0.20;
const SPOT: f32 = 21.0;
/// So much of the way down a tap goes, however short it was.
const SEEN: f32 = 0.92;

/// How a key stands at this moment.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Answer {
    /// How far it is down, 0 to 1.
    pub down: f32,
    /// How far the finger has pulled it, points.
    way: (f32, f32),
    /// Where on the screen the finger came down.
    from: (f32, f32),
}

/// So far beyond its place a key of this radius can reach.
pub fn most(r: f32) -> f32 {
    OUT * r / OF
}

impl Answer {
    pub fn rests(&self) -> bool {
        self.down == 0.0 && self.way == (0.0, 0.0)
    }
    /// How much the finger pulls, 0 to 1, and which way.
    fn pull(&self) -> (f32, f32) {
        ((self.way.0.hypot(self.way.1) / REACH).min(1.0), self.way.1.atan2(self.way.0))
    }
    /// How far its rim is from the middle in the direction `angle`, for a key of the radius `r`.
    pub fn rim(&self, r: f32, angle: f32) -> f32 {
        let (k, to) = self.pull();
        let c = (angle - to).cos();
        let (near, far) = (((1.0 + c) / 2.0).powf(NARROW), ((1.0 - c) / 2.0).powf(1.4));
        r + (-GIVES * self.down * (1.0 - k * near) + (OUT * near - FAR * far) * k) * r / OF
    }
    /// So far its sign stands beside its middle.
    pub fn sign(&self) -> (f32, f32) {
        let (k, to) = self.pull();
        (to.cos() * LEANS * k, to.sin() * LEANS * k)
    }
    /// Its ground, the middle at `at` (points on the screen), in the colour `fill`.
    pub fn draw(&self, cv: &mut Canvas, at: (f32, f32), r: f32, fill: Color) {
        let (mx, my, px) = (at.0 * SCALE, at.1 * SCALE, r * SCALE);
        let (least, most_px) = (px - (GIVES + FAR) * r / OF * SCALE - 1.0, px + most(r) * SCALE + 1.0);
        // light on a dark key, and a shadow on a white one
        let (light, much) = if fill >> 8 & 255 < 0x80 { (0xFFFF_FFFF, LIGHT) } else { (0xFF00_0000, 0.7 * LIGHT) };
        let alpha = if fill >> 24 == 0xFE { 0xFE00_0000 } else { 0xFF00_0000 };
        let much = much * self.down.clamp(0.0, 1.0);
        let within = |v: f32| v.clamp(-r, r) * SCALE;
        let spot = (mx + within(self.from.0 - at.0 + 0.7 * self.way.0), my + within(self.from.1 - at.1 + 0.7 * self.way.1));
        let reach = SPOT * r / OF * SCALE;
        let clip = Rect::new((mx - most_px).floor() as i32, (my - most_px).floor() as i32, (mx + most_px).ceil() as i32, (my + most_px).ceil() as i32).intersect(cv.clip());
        for y in clip.y0..clip.y1 {
            for x in clip.x0..clip.x1 {
                let (dx, dy) = (x as f32 + 0.5 - mx, y as f32 + 0.5 - my);
                let far = dx.hypot(dy);
                let own = if far <= least {
                    255
                } else if far >= most_px {
                    0
                } else {
                    ((self.rim(r, dy.atan2(dx)) * SCALE - far + 0.5).clamp(0.0, 1.0) * 255.0 + 0.5) as u8
                };
                if own > 0 {
                    // (all of it in the middle, half of it not quite half way out, and nothing at the end)
                    let t = (x as f32 + 0.5 - spot.0).hypot(y as f32 + 0.5 - spot.1) / reach;
                    let lit = if t < 0.45 { 1.0 - t / 0.9 } else { (0.5 * (1.0 - t) / 0.55).max(0.0) };
                    cv.blend8(x, y, if lit * much > 0.002 { (crate::mix(fill, light, lit * much) & 0x00FF_FFFF) | alpha } else { fill }, own);
                }
            }
        }
    }
}

struct Key<H> {
    hit: H,
    /// A finger is on it; it was let go, and comes back as soon as it was seen going down.
    held: bool,
    down: Motion,
    x: Motion,
    y: Motion,
    from: (f32, f32),
}

/// The keys a finger is on or that still come back. `H` is what the application calls a key.
pub struct Alive<H> {
    keys: Vec<Key<H>>,
    /// The finger left the key it came down on.
    left: bool,
    at: Option<Instant>,
}
impl<H> Default for Alive<H> {
    fn default() -> Self {
        Alive { keys: Vec::new(), left: false, at: None }
    }
}

impl<H: PartialEq + Clone> Alive<H> {
    /// A finger comes down on a key, at (x, y) on the screen.
    pub fn down(&mut self, hit: H, x: f32, y: f32) {
        self.up();
        let at = self.keys.iter().position(|k| k.hit == hit).unwrap_or_else(|| {
            let still = || Motion::at(0.0);
            self.keys.push(Key { hit, held: false, down: still(), x: still(), y: still(), from: (x, y) });
            self.keys.len() - 1
        });
        self.at.get_or_insert_with(crate::frame::time);
        let k = &mut self.keys[at];
        (k.held, k.from) = (true, (x, y));
        k.down.aim(1.0);
    }
    /// It goes on, and the key with it. (Also one that comes back to a key it has left.)
    pub fn moved(&mut self, x: f32, y: f32) {
        self.left = false;
        if let Some(k) = self.keys.iter_mut().find(|k| k.held) {
            let (dx, dy) = (x - k.from.0, y - k.from.1);
            let short = (REACH / dx.hypot(dy).max(REACH)).min(1.0);
            k.x.aim(dx * short);
            k.y.aim(dy * short);
            k.down.aim(1.0);
        }
    }
    /// It left the key without being lifted.
    pub fn leave(&mut self) {
        self.left = true;
        self.keys.iter_mut().filter(|k| k.held).for_each(let_go);
    }
    /// It is lifted, or what it does belongs to something else now.
    pub fn up(&mut self) {
        self.left = false;
        for k in &mut self.keys {
            k.held = false;
            k.x.aim(0.0);
            k.y.aim(0.0);
        }
    }
    /// One frame further. True while something still moves.
    pub fn step(&mut self, now: Instant) -> bool {
        let dt = self.at.map_or(1.0 / 60.0, |at| now.saturating_duration_since(at).as_secs_f32());
        let left = self.left;
        self.keys.retain_mut(|k| {
            let on = k.held && !left;
            if !on && k.down.target != 0.0 && k.down.value >= SEEN {
                let_go(k);
            }
            let go = |m: &mut Motion, by: &Spring, precision: f32| {
                if m.moving() {
                    m.step(dt, by, precision);
                }
            };
            let by = if k.down.target > 0.0 { &IN } else { &BACK };
            go(&mut k.down, by, 0.004);
            for m in [&mut k.x, &mut k.y] {
                go(m, if on { &FOLLOW } else { &BACK }, 0.05);
            }
            k.held || k.down.target != 0.0 || [&k.down, &k.x, &k.y].iter().any(|m| m.moving())
        });
        let moves = self.keys.iter().any(|k| [&k.down, &k.x, &k.y].iter().any(|m| m.moving()) || !k.held && k.down.target != 0.0);
        self.at = moves.then_some(now);
        moves
    }
    /// How this key stands now.
    pub fn of(&self, hit: &H) -> Answer {
        self.keys.iter().find(|k| k.hit == *hit).map_or_else(Answer::default, |k| Answer { down: k.down.value, way: (k.x.value, k.y.value), from: k.from })
    }
    /// All of them stand still at once: another page.
    pub fn rest(&mut self) {
        *self = Alive::default();
    }
}
fn let_go<H>(k: &mut Key<H>) {
    k.down.aim(0.0);
    k.x.aim(0.0);
    k.y.aim(0.0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;
    use std::time::Duration;

    /// What a key does while a finger comes down at its middle and goes `to`, stays there, and is let go after `held` ms: a value each frame.
    fn way(to: (f32, f32), held: u64, ms: u64) -> Vec<Answer> {
        let mut a = Alive::default();
        let begin = crate::frame::time();
        a.down("back", 34.0, 42.0);
        let mut out = Vec::new();
        for at in (0..=ms).step_by(16) {
            if at == 48 && at < held {
                a.moved(34.0 + to.0, 42.0 + to.1);
            }
            if at >= held && at < held + 16 {
                a.up();
            }
            a.step(begin + Duration::from_millis(at));
            out.push(a.of(&"back"));
        }
        assert!(a.keys.is_empty() && !a.step(begin + Duration::from_millis(ms + 16)), "it rests in the end");
        out
    }

    #[test]
    fn its_rim_flows_to_the_finger_and_it_stays_where_it_is() {
        for to in [(40.0, 0.0), (0.0, -60.0), (-14.0, 14.0), (300.0, 300.0)] {
            let all = way(to, 600, 1_400);
            let angle = to.1.atan2(to.0);
            let held = all[30];
            let pull = (to.0.hypot(to.1) / REACH).min(1.0);
            // to the finger by a few points and no further, on the other side a little inwards
            assert!((held.rim(22.0, angle) - 22.0 - OUT * pull + GIVES * (1.0 - pull)).abs() < 0.2, "{to:?}: {}", held.rim(22.0, angle));
            assert!((18.7..21.0).contains(&held.rim(22.0, angle + PI)), "{to:?}: {}", held.rim(22.0, angle + PI));
            let (x, y) = held.sign();
            assert!((x.hypot(y) - LEANS * pull).abs() < 0.05 && (y.atan2(x) - angle).abs() < 0.01);
            // in every moment, whichever way one looks, it is within its place and what it may reach
            for a in &all {
                assert!((0..36).all(|n| (18.7..=22.0 + most(22.0) + 0.01).contains(&a.rim(22.0, n as f32 * PI / 18.0))), "{to:?}");
            }
            // it comes back without a swing: never beyond its middle on the other side, and each frame nearer
            let back: Vec<f32> = all[39..].iter().map(|a| a.way.0 * angle.cos() + a.way.1 * angle.sin()).collect();
            assert!(back.windows(2).all(|w| w[1] <= w[0] + 1e-3 && w[1] >= -1e-3), "{to:?}: {back:?}");
            assert!(back[back.len() - 1] == 0.0 && back[20] < 0.6, "a third of a second: {back:?}");
        }
    }

    #[test]
    fn a_short_tap_is_seen_whole() {
        let all = way((0.0, 0.0), 16, 900);
        assert!(all.iter().map(|a| a.down).fold(0.0, f32::max) >= SEEN);
        assert!(all[1].down > 0.1, "at once: {}", all[1].down);
        assert!(all.iter().all(|a| a.sign() == (0.0, 0.0)));
    }

    /// At rest it is the circle; pressed, light lies where the finger is and not on the other side; pulled, nothing of it is beyond what it may reach.
    #[test]
    fn it_is_drawn_as_it_stands() {
        const FILL: Color = 0xFF23_2323;
        let page = |a: Answer| {
            let mut c = Canvas::new(crate::W, crate::H);
            a.draw(&mut c, (34.0, 42.0), 22.0, FILL);
            c
        };
        let mut own = Canvas::new(crate::W, crate::H);
        own.circle(34.0 * SCALE, 42.0 * SCALE, 22.0 * SCALE, FILL);
        let rest = page(Answer::default());
        let off = rest.px.iter().zip(own.px.iter()).map(|(a, b)| (a & 255).abs_diff(b & 255)).max().unwrap();
        assert!(off <= 6, "{off}");
        let at = |c: &Canvas, x: f32, y: f32| c.px[(y * SCALE) as usize * crate::W + (x * SCALE) as usize] & 255;
        let pressed = page(Answer { down: 1.0, way: (0.0, 0.0), from: (24.0, 42.0) });
        assert!(at(&pressed, 24.0, 42.0) > 0x40 && at(&pressed, 50.0, 42.0) <= 0x26, "{:x} {:x}", at(&pressed, 24.0, 42.0), at(&pressed, 50.0, 42.0));
        let pulled = page(Answer { down: 1.0, way: (34.0, 0.0), from: (34.0, 42.0) });
        let wide: Vec<usize> = (0..200).filter(|x| pulled.px[84 * crate::W + x] & 255 > 0x10).collect();
        let (l, r) = (wide[0] as f32 / SCALE, *wide.last().unwrap() as f32 / SCALE);
        assert!((14.0..16.0).contains(&l) && (61.5..63.0).contains(&r), "{l} to {r}: it stays, and flows to the right");
        // a white key gets no light, but a shade
        let mut c = Canvas::new(crate::W, crate::H);
        Answer { down: 1.0, way: (0.0, 0.0), from: (34.0, 42.0) }.draw(&mut c, (34.0, 42.0), 22.0, 0xFFFF_FFFF);
        assert!((0xd6..0xe4).contains(&at(&c, 34.0, 42.0)), "{:x}", at(&c, 34.0, 42.0));
    }

    /// Left without being lifted, it lets go; the finger that comes back has it again.
    #[test]
    fn a_finger_that_leaves_lets_go_and_has_it_again() {
        let mut a = Alive::default();
        let mut now = crate::frame::time();
        let mut go = |a: &mut Alive<&'static str>, ms: u64| {
            for _ in 0..ms / 16 {
                now += Duration::from_millis(16);
                a.step(now);
            }
        };
        a.down("plus", 40.0, 700.0);
        go(&mut a, 300);
        a.leave();
        go(&mut a, 600);
        assert!(a.of(&"plus").rests() && a.keys.len() == 1);
        a.moved(44.0, 700.0);
        go(&mut a, 300);
        assert!(a.of(&"plus").down > 0.98 && a.of(&"plus").sign().0 > 0.2);
        // another key: the first one comes back while that goes down
        a.down("mic", 264.0, 700.0);
        assert!(!a.of(&"plus").rests());
        a.rest();
        assert!(a.of(&"mic").rests());
    }
}
