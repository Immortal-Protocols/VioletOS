//! What a key does under a finger, the same in every application.
//!
//! It gives in: it gets a little smaller, by 3 % of its shorter side and never by more than 1.5 points on a side, and its ground gets
//! lighter, both within 80 ms. Let go it comes back in a quarter of a second, without swinging. Nothing ever leaves its place or takes
//! the room beside it. (It grew by 4 points on every side, leaned after the finger and swung back twice. 25 December, the owner: "the
//! physical scale on the button is a bit too much, I want more like Apple ... it's about beauty ... subtle gesture design".) A tap too
//! short to be seen is shown whole before it comes back.
//!
//! ```ignore
//! // in the state of the application: touch: Touch<Hit>
//! touch.down(hit);  touch.up();                             // a finger
//! let still_moves = touch.step(frame::time());               // once a frame
//! let k = touch.of(&hit);                                    // where the key is drawn
//! let (x, y, w, h) = k.rect(x, y, w, h);
//! let fill = violet::mix(dark::KEY, dark::DOWN, k.tone);
//! ```
use super::spring::{spring, Motion};
use super::tokens::Spring;
use std::time::Instant;

/// So much smaller a key gets, as a share of its shorter side, and the most of it on one side, in points.
pub const GIVES: f32 = 0.03;
const MOST: f32 = 1.5;

const DOWN: Spring = spring(0.11, 1.0);
const UP: Spring = spring(0.26, 0.95);
const TONE: Spring = spring(0.08, 1.0);
const TONE_UP: Spring = spring(0.22, 1.0);
/// So much of the way a tap goes, however short it was.
const SEEN: f32 = 0.92;

/// How a key stands at this moment.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pressed {
    /// How much of the pressed ground it has, 0 to 1.
    pub tone: f32,
    /// How far it has given in: 1 under a finger, 0 at rest.
    pub grow: f32,
}

impl Pressed {
    pub fn rests(&self) -> bool {
        *self == Pressed::default()
    }
    /// How far it reaches over its place on each side now, for a key of this size: less than nothing, it gives in.
    pub fn over(&self, w: f32, h: f32) -> f32 {
        -(w.min(h) * GIVES / 2.0).min(MOST) * self.grow
    }
    /// Where a key that has its place at (x, y, w, h) stands now.
    pub fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> (f32, f32, f32, f32) {
        if self.rests() {
            return (x, y, w, h);
        }
        let by = self.over(w, h);
        (x - by, y - by, w + 2.0 * by, h + 2.0 * by)
    }
    /// A circle's middle and radius, the same way.
    pub fn circle(&self, cx: f32, cy: f32, r: f32) -> (f32, f32, f32) {
        (cx, cy, r + self.over(2.0 * r, 2.0 * r))
    }
    /// How large what stands in a key of this size is: its sign gives in with it.
    pub fn scale(&self, w: f32, h: f32) -> f32 {
        1.0 + 2.0 * self.over(w, h) / w.min(h).max(1.0)
    }
}

struct Key<H> {
    hit: H,
    /// A finger is on it; it was let go, and comes back as soon as it was seen going down.
    held: bool,
    grow: Motion,
    tone: Motion,
}

/// The keys a finger is on or that still come back: of one page, or of a whole application. `H` is what the application calls a key.
pub struct Touch<H> {
    keys: Vec<Key<H>>,
    /// The finger left the key it came down on; back on it, the key is pressed again.
    left: bool,
    /// The moment of the last step, or of the touch that began the movement.
    at: Option<Instant>,
}
impl<H> Default for Touch<H> {
    fn default() -> Self {
        Touch { keys: Vec::new(), left: false, at: None }
    }
}

impl<H: PartialEq + Clone> Touch<H> {
    /// A finger comes down on a key.
    pub fn down(&mut self, hit: H) {
        self.up();
        self.left = false;
        // one that still comes back is caught where it is
        let at = self.keys.iter().position(|k| k.hit == hit).unwrap_or_else(|| {
            let still = || Motion::at(0.0);
            self.keys.push(Key { hit, held: false, grow: still(), tone: still() });
            self.keys.len() - 1
        });
        self.at.get_or_insert_with(crate::frame::time);
        let k = &mut self.keys[at];
        k.held = true;
        k.grow.aim(1.0);
        k.tone.aim(1.0);
    }
    /// It left the key without being lifted, and came back to it.
    pub fn leave(&mut self) {
        self.left = true;
        if let Some(k) = self.keys.iter_mut().find(|k| k.held) {
            let_go(k);
        }
    }
    pub fn back(&mut self) {
        self.left = false;
        if let Some(k) = self.keys.iter_mut().find(|k| k.held) {
            k.grow.aim(1.0);
            k.tone.aim(1.0);
        }
    }
    /// It is lifted, or what it does belongs to something else now (a list that scrolls).
    pub fn up(&mut self) {
        self.left = false;
        for k in &mut self.keys {
            k.held = false;
        }
    }
    /// The key a finger is on now.
    pub fn held(&self) -> Option<&H> {
        self.keys.iter().find(|k| k.held && !self.left).map(|k| &k.hit)
    }
    /// Every key that does not rest: a finger is on it, or it still comes back.
    pub fn alive(&self) -> impl Iterator<Item = &H> {
        self.keys.iter().map(|k| &k.hit)
    }
    /// One frame further. True while something still moves.
    pub fn step(&mut self, now: Instant) -> bool {
        let dt = self.at.map_or(1.0 / 60.0, |at| now.saturating_duration_since(at).as_secs_f32());
        let moves = self.step_by(dt);
        self.at = moves.then_some(now);
        moves
    }
    /// One frame further, for whoever draws only what is another than before: the keys that moved in it. (One that got where it goes in
    /// this very frame, or that came to rest and is forgotten, is among them, and nothing says any more that it moves.)
    pub fn stepped(&mut self, now: Instant) -> Vec<H> {
        let stood: Vec<(H, Pressed)> = self.alive().map(|h| (h.clone(), self.of(h))).collect();
        self.step(now);
        stood.into_iter().filter(|(h, was)| self.of(h) != *was).map(|(h, _)| h).collect()
    }
    /// The same by the seconds that went by, for whoever keeps a clock of their own.
    pub fn step_by(&mut self, dt: f32) -> bool {
        let left = self.left;
        let go = |m: &mut Motion, by: &Spring, precision: f32| {
            if m.moving() {
                m.step(dt, by, precision);
            }
        };
        self.keys.retain_mut(|k| {
            let down = k.held && !left;
            if !down && k.grow.target != 0.0 && k.grow.value >= SEEN {
                let_go(k);
            }
            let grows = if k.grow.target > 0.0 { &DOWN } else { &UP };
            go(&mut k.grow, grows, 0.002);
            let tone = if k.tone.target > 0.0 { &TONE } else { &TONE_UP };
            go(&mut k.tone, tone, 0.004);
            k.held || k.grow.moving() || k.tone.moving() || k.grow.target != 0.0
        });
        self.keys.iter().any(|k| k.grow.moving() || k.tone.moving() || (!k.held && k.grow.target != 0.0))
    }
    /// How this key stands now.
    pub fn of(&self, hit: &H) -> Pressed {
        self.keys.iter().find(|k| k.hit == *hit).map_or_else(Pressed::default, |k| {
            // (the ground is never lighter than pressed, nor darker than at rest)
            Pressed { tone: k.tone.value.clamp(0.0, 1.0), grow: k.grow.value }
        })
    }
    /// All of it stands still at once: another page, or somebody who does not want movement.
    pub fn rest(&mut self) {
        self.keys.clear();
        (self.left, self.at) = (false, None);
    }
}

fn let_go<H>(k: &mut Key<H>) {
    k.grow.aim(0.0);
    k.tone.aim(0.0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn what_moved_in_a_frame_is_told_once_and_for_the_last_time_when_it_rests() {
        let mut t = Touch::default();
        t.down("key");
        let mut now = crate::frame::time();
        let mut frame = |t: &mut Touch<&'static str>, ms: u64| {
            now += Duration::from_millis(ms);
            t.stepped(now)
        };
        assert_eq!(frame(&mut t, 16), ["key"]);
        // (a frame that came late: it is down within it)
        assert_eq!(frame(&mut t, 900), ["key"]);
        assert!(frame(&mut t, 16).is_empty(), "a finger that only stays there moves nothing");
        t.up();
        assert_eq!(frame(&mut t, 16), ["key"]);
        while t.alive().next().is_some() {
            assert!(!frame(&mut t, 16).is_empty(), "its last frame is one too");
        }
        assert!(frame(&mut t, 16).is_empty());
    }

    /// The way of a key, a value every 4 ms, for a finger that stays `held` ms.
    fn way(held: u64, ms: u64) -> Vec<(u64, Pressed)> {
        let mut t = Touch::default();
        t.down("key");
        let begin = crate::frame::time();
        let mut out = Vec::new();
        for at in (0..=ms).step_by(4) {
            if at >= held && t.held().is_some() {
                t.up();
            }
            t.step(begin + Duration::from_millis(at));
            out.push((at, t.of(&"key")));
        }
        out
    }

    #[test]
    fn a_key_gives_in_under_the_finger_and_comes_back_without_swinging() {
        let w = way(200, 1200);
        let at = |ms: u64| w.iter().find(|p| p.0 == ms).unwrap().1;
        assert!(at(92).grow > 0.93 && at(60).tone > 0.9, "down after 90 ms: {:?}", at(92));
        assert!(w.iter().all(|p| (-0.01..=1.0).contains(&p.1.grow)), "it never gets larger than it is at rest");
        assert!(at(200 + 260).grow < 0.08, "back in a quarter of a second: {:?}", at(460));
        assert!(w.last().unwrap().1.rests(), "then it rests: {:?}", w.last());
        // a round key of 64: 62 under the finger, in the same place
        assert_eq!(Pressed { grow: 1.0, tone: 1.0 }.circle(100.0, 100.0, 32.0), (100.0, 100.0, 32.0 - 0.96));
    }

    #[test]
    fn a_short_tap_is_seen_whole() {
        let w = way(8, 1200);
        assert!(w.iter().any(|p| p.1.grow >= SEEN), "however short it was");
        assert!(w.last().unwrap().1.rests());
    }

    #[test]
    fn a_finger_that_goes_somewhere_else_lets_go_of_it() {
        let mut t = Touch::default();
        t.down(1);
        let begin = crate::frame::time();
        for i in 0..60u64 {
            t.step(begin + Duration::from_millis(8 * i));
        }
        let (x, y, w, h) = t.of(&1).rect(100.0, 100.0, 64.0, 64.0);
        assert!(x + w / 2.0 == 132.0 && y + h / 2.0 == 132.0 && w == h, "it stays where it is: {x} {y} {w} {h}");
        t.leave();
        for i in 60..400u64 {
            t.step(begin + Duration::from_millis(8 * i));
        }
        assert!(t.of(&1).grow.abs() < 0.01 && t.held().is_none(), "the finger is somewhere else");
    }

    #[test]
    fn a_wide_key_gives_in_no_more_than_a_round_one() {
        let p = Pressed { grow: 1.0, tone: 1.0 };
        let (x, y, w, h) = p.rect(12.0, 700.0, 336.0, 60.0);
        assert!((x - 12.9).abs() < 1e-3 && (y - 700.9).abs() < 1e-3 && (w - 334.2).abs() < 1e-3 && (h - 58.2).abs() < 1e-3);
        assert_eq!(p.over(332.0, 332.0), -MOST, "a large tile neither");
    }
}
