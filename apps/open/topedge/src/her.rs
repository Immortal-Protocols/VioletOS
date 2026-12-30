//! What stands right of the camera beside a word of hers: her ring, or what grows while she builds. **It is one thing, whatever the word is** (28 December 2026, the owner: "the switch between thinking, loading, listening is super weird,
//! it just cuts; it should smoothly change between, like ChatGPT does it"). The word is another one each time (card.rs); this stays, goes to its new place with the black, and goes over from one state into the next as her ring does
//! (faceplate/ring.rs). For whoever has a flower for an app that is built (faceplate/made.rs `flower`), its dots fall together into a seed, and that comes up out of it; and where the flower was it gets pale, and she is there again.
use violet::{
    faceplate::{made, made::{Blooms, What}, ring::{Mode, Ring, POINTS}, spring::{smoothstep, spring, Motion}, tokens::Spring, SCALE},
    Canvas, Rect,
};
use crate::draw::{BLACK, WHITE};

/// What it is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sign {
    Ring(Mode),
    /// What is made: an app, which is the flower, or the phone.
    Made(What),
}
/// The ring's box, that of what is made, and the flower's: that is 24 high.
pub const RING: f32 = 28.0;
const MADE: f32 = 25.7;
const FLOWER: f32 = 25.0;
/// It goes to its place with the black's own width, comes and goes, and turns from the ring into what is made.
pub const GOES: Spring = spring(0.56, 1.0);
const COMES: Spring = spring(0.26, 1.0);
const LEAVES: Spring = spring(0.13, 1.0);
const TURNS: Spring = spring(0.62, 1.0);
/// Its picture's side (points).
pub const ROOM: f32 = 40.0;

/// It begins once so much of her ring has fallen into its seed.
const BEGINS: f32 = 0.35;

pub struct Her {
    x: Motion,
    seen: Motion,
    wait: f32,
    /// How much of what is made there is instead of the ring, and which it is or was last.
    made: Motion,
    what: What,
    /// How far that is seen to be. (It keeps that as it goes: the word that comes knows nothing of it, and the flower was whole for a picture.)
    pub grown: f32,
    /// Nobody says how far it is: a flower goes through its whole film instead, again and again, until it is `built`.
    pub loops: bool,
    pub built: bool,
    flower: Blooms,
    ring: Ring,
}
impl Default for Her {
    fn default() -> Self {
        Her { x: Motion::at(0.0), seen: Motion::at(0.0), wait: 0.0, made: Motion::at(0.0), what: What::App, grown: 0.0, loops: false, built: false, flower: Blooms::default(), ring: Ring::new(POINTS) }
    }
}
impl Her {
    pub fn is(&self) -> bool {
        self.seen.value > 0.0
    }
    pub fn moving(&self) -> bool {
        self.x.moving() || self.seen.moving() || self.wait > 0.0 || self.made.moving()
    }
    /// A flower stands there (another picture of it with each beat of the edge, as of her ring): whether it is in full bloom.
    pub fn flower(&self) -> Option<bool> {
        (self.is() && self.is_flower()).then(|| self.flower.whole())
    }
    /// How far the film of it is (s), and how much of it is there.
    #[cfg(test)]
    pub fn film(&self) -> (f32, f32) {
        self.flower.at()
    }
    /// What is made is an app, and that is seen as a flower, not as her dots, which set down on its tile (`made::dots`).
    fn blooms(&self) -> bool {
        self.what == What::App && made::flower()
    }
    fn is_flower(&self) -> bool {
        self.blooms() && self.made.target > 0.5 && self.seen.target > 0.0
    }
    pub fn x(&self) -> f32 {
        self.x.value
    }
    /// It is this now, its middle there; None: it goes. `now`: by the phone's clock, as the ring on her page. `after`: how long until there is black for it, when nothing of it was there.
    pub fn stands(&mut self, sign: Option<(Sign, f32)>, now: f64, after: f32, still: bool) {
        let Some((sign, x)) = sign else {
            self.wait = 0.0;
            if still { self.seen.set(0.0) } else if self.seen.target != 0.0 { self.seen.aim(0.0) }
            return;
        };
        if matches!(sign, Sign::Made(What::App)) && !self.is_flower() && (self.made.value < 0.3 || self.seen.value <= 0.02) {
            self.flower = Blooms::default();
        }
        let to = if let Sign::Made(what) = sign { self.what = what; 1.0 } else { 0.0 };
        if self.seen.value <= 0.02 && self.seen.target == 0.0 || still {
            (self.x.set(x), self.made.set(to));
            self.wait = if still { 0.0 } else { after };
            if let Sign::Ring(mode) = sign {
                self.ring = Ring::settled(POINTS, mode, now);
            }
            self.seen.target = 1.0;
            if still {
                self.seen.set(1.0);
            }
        } else {
            if self.x.target != x { self.x.aim(x) }
            if self.made.target != to { self.made.aim(to) }
            self.seen.target = 1.0;
        }
        if let Sign::Ring(mode) = sign {
            self.ring.set(mode);
        }
    }
    /// What she makes is so far: her ring closes to a line as far as that.
    pub fn closes(&mut self, share: f32) {
        self.ring.fetched(share);
    }
    pub fn step(&mut self, dt: f32, now: f64, voice: f32) {
        self.ring.push(voice);
        self.ring.advance_to(now);
        self.x.step_evenly(dt, &GOES, crate::liquid::PACE);
        self.made.step(dt, &TURNS, 0.004);
        if self.is_flower() && self.made.value >= BEGINS && self.wait <= 0.0 {
            // (it comes up to where it is by now)
            let up = smoothstep(BEGINS, 1.0, self.made.value);
            self.flower.step((!self.loops).then_some(self.grown * up), self.built, dt);
        }
        if self.wait > 0.0 {
            self.wait -= dt;
            return;
        }
        self.seen.step(dt, if self.seen.target > 0.0 { &COMES } else { &LEAVES }, 0.004);
    }
    /// All of it, on black, its middle in the middle of the picture and as far from that as `[right, down]` says (a part of a device pixel). `there`: how much of all of it there is, and `size`: how large it is by now (it goes with the black: carried.rs).
    pub fn draw(&self, cv: &mut Canvas, [right, down]: [f32; 2], (there, size): (f32, f32), now: f64) {
        let [ring, made_box, flower] = [RING, MADE, FLOWER].map(|v| v * size);
        let room: Rect = cv.bounds();
        cv.fill(room, BLACK);
        let there = there * self.seen.value.clamp(0.0, 1.0);
        let (cx, cy) = (cv.w as f32 / 2.0 / SCALE + right / SCALE, cv.h as f32 / 2.0 / SCALE + down / SCALE);
        let made = self.made.value.clamp(0.0, 1.0);
        let ink = |k: f32| violet::mix(BLACK, WHITE, there * k) | BLACK;
        let towards = self.made.target > 0.5;
        if made < 0.995 {
            // (towards a flower its dots fall into the seed, at the foot of that; from one it is there as that gets pale)
            if towards && self.blooms() {
                self.ring.draw_falling(cv, (cx, cy), ring, WHITE, there, made::flower_begins(flower), smoothstep(0.0, 0.72, made));
            } else {
                self.ring.draw_faint(cv, cx, cy, ring, WHITE, there * (1.0 - smoothstep(0.0, 0.72, made)));
            }
        }
        if made > 0.005 {
            let (side, k) = if self.blooms() { (flower, if towards { smoothstep(0.35, 0.5, made) } else { smoothstep(0.28, 0.95, made) }) } else { (made_box, smoothstep(0.28, 0.95, made)) };
            if self.blooms() {
                self.flower.draw(cv, (cx, cy), side, WHITE, there * k);
            } else if ink(k) != BLACK {
                made::small(cv, (cx, cy), side, self.what, self.grown, now, ink(k));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(h: &mut Her, grown: f32) -> Vec<u32> {
        h.grown = grown;
        let mut cv = Canvas::new((ROOM * SCALE) as usize, (ROOM * SCALE) as usize);
        h.draw(&mut cv, [0.0; 2], (1.0, 1.0), 3.0);
        cv.px.iter().map(|c| c & 255).collect()
    }
    /// From one state into every other, the flower too: there is never nothing there, and from one picture to the next hardly anything is another. It never comes anew.
    #[test]
    fn it_never_cuts() {
        let _look = violet::faceplate::look::hold_worn();
        // (and with her dots, which make the app's tile, for whoever has those from the OS Store)
        for work in ["ring", "dots", "flower", "blossom"] {
            violet::faceplate::look::put_on("work", work);
            let all = [Sign::Ring(Mode::Listen), Sign::Ring(Mode::Think), Sign::Made(What::App), Sign::Ring(Mode::Speak), Sign::Made(What::Phone), Sign::Ring(Mode::Load), Sign::Made(What::App), Sign::Ring(Mode::Listen)];
            let mut h = Her::default();
            let mut now = 5.0;
            h.stands(Some((all[0], 300.0)), now, 0.0, false);
            let step = |h: &mut Her, now: &mut f64| {
                *now += 1.0 / 60.0;
                h.step(1.0 / 60.0, *now, 0.0);
            };
            (0..60).for_each(|_| step(&mut h, &mut now));
            let mut was = picture(&mut h, 0.7);
            for (n, sign) in all.into_iter().enumerate().skip(1) {
                h.stands(Some((sign, 300.0 - n as f32)), now, 0.0, false);
                for i in 0..70 {
                    step(&mut h, &mut now);
                    let is = picture(&mut h, 0.7);
                    let light = |p: &[u32]| p.iter().sum::<u32>();
                    assert!(light(&is) > 6_000, "to {sign:?}, picture {i}: {} is left of it", light(&is));
                    let other = is.iter().zip(&was).map(|(a, b)| a.abs_diff(*b)).sum::<u32>() as f32 / light(&was).max(light(&is)) as f32;
                    // (a dot that goes on by its own width is one that went and one that came)
                    assert!(other < 1.3, "to {sign:?}, picture {i}: {other} of it is another at once");
                    was = is;
                }
                assert!(!h.moving() && (h.x() - 300.0 + n as f32).abs() < 0.01);
            }
            h.stands(None, now, 0.0, false);
            (0..20).for_each(|_| step(&mut h, &mut now));
            assert!(!h.is());
        }
        violet::faceplate::look::put_on("work", "ring");
    }

    /// Nobody says how far the work is: the flower goes through its film again and again. Built, it is in full bloom soon, wherever it was, and stays so; it never goes back but where it goes out and is there again.
    #[test]
    fn it_blooms_again_and_again_until_it_is_built() {
        let _look = violet::faceplate::look::hold_worn();
        // (how long its film is; between which moments of it (s) it stands in bloom; and where it is with half of the work: the one that acts stands at one of its rests)
        for (work, long, bloom, half) in [("flower", 100.0 / 12.0, (57.0 / 12.0, 6.51), 37.0 / 12.0), ("blossom", 9.0, (5.0, 6.1), 2.6)] {
            violet::faceplate::look::put_on("work", work);
            let begun = || {
                let mut h = Her { loops: true, ..Her::default() };
                h.stands(Some((Sign::Made(What::App), 300.0)), 0.0, 0.0, false);
                h
            };
            let step = |h: &mut Her| h.step(1.0 / 60.0, 0.0, 0.0);
            let mut h = begun();
            let (mut was, mut starts) = (0.0, 0);
            for i in 0..(2.5 * long * 60.0) as usize {
                step(&mut h);
                let (t, light) = h.flower.at();
                assert!(light == 1.0 && (t - was < 0.03 && t >= was || t < 0.03), "{work} {i}: {was} to {t}");
                starts += usize::from(t < was);
                was = t;
            }
            assert_eq!(starts, 2);
            for n in [1, 60, 200, 330, 500, 700, 800] {
                let mut h = begun();
                (0..n).for_each(|_| step(&mut h));
                h.built = true;
                let ((mut t, mut light), mut frames) = (h.flower.at(), 0);
                while h.flower() != Some(true) {
                    step(&mut h);
                    let is = h.flower.at();
                    assert!((is.0 >= t || is.1 == 0.0) && (is.1 - light).abs() < 0.12, "{work} {n}: {t} {light} to {is:?}");
                    ((t, light), frames) = (is, frames + 1);
                    assert!(frames < 170, "{work} {n}: {is:?}");
                }
                (0..60).for_each(|_| step(&mut h));
                assert!((bloom.0..=bloom.1).contains(&h.flower.at().0) && h.flower() == Some(true), "{work} {n}: {:?}", h.flower.at());
            }
            // (and with a share it is as far as that, and stays there)
            let mut h = begun();
            (h.loops, h.grown) = (false, 0.5);
            (0..330).for_each(|_| step(&mut h));
            assert!((h.flower.at().0 - half).abs() < 0.01 && h.flower() == Some(false), "{work}: {:?}", h.flower.at());
        }
        violet::faceplate::look::put_on("work", "ring");
    }
}
