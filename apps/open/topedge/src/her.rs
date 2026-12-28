//! What stands right of the camera beside a word of hers: her ring, or what grows while she builds. **It is one thing, whatever the word is** (28 December 2026, the owner: "the switch between thinking, loading, listening is super weird,
//! it just cuts; it should smoothly change between, like ChatGPT does it"). The word is another one each time (card.rs); this stays, goes to its new place with the black, and goes over from one state into the next as her ring does
//! (faceplate/ring.rs). Where something is built its dots fall together into a seed, and the flower comes up out of that; and where the flower was it gets pale, and she is there again.
use violet::{
    faceplate::{made, made::What, ring::{Mode, Ring, POINTS}, spring::{smoothstep, spring, Motion}, tokens::Spring, SCALE},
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
pub const GOES: Spring = spring(0.42, 1.0);
const COMES: Spring = spring(0.26, 1.0);
const LEAVES: Spring = spring(0.13, 1.0);
const TURNS: Spring = spring(0.62, 1.0);
/// Its picture's side (points).
pub const ROOM: f32 = 40.0;

/// While an app is built its flower draws itself, stands, gets pale, and is drawn again, until it is built (903; 28 December 2026, the owner: "the drawing of the flower can just loop until it's done building"): each in so many seconds.
/// How far the work is, is said by the tile on Home and on her page.
const DRAWS: f32 = 3.2;
const STANDS: f32 = 0.5;
const PALES: f32 = 0.3;
/// It is built: it draws on to its end from where it is, at the speed it has and then faster; if it was getting pale it is back in this.
const FINISHES: Spring = spring(0.86, 1.0);
const BACK: f32 = 0.15;
/// It begins once so much of her ring has fallen into its seed.
const BEGINS: f32 = 0.35;
#[derive(Clone, Copy)]
struct Flower {
    t: f32,
    light: f32,
    ends: Option<Motion>,
}
impl Flower {
    const NEW: Flower = Flower { t: 0.0, light: 1.0, ends: None };
    fn far(&self) -> f32 {
        self.ends.map_or(smoothstep(0.0, DRAWS, self.t), |m| m.value.clamp(0.0, 1.0))
    }
    fn step(&mut self, dt: f32, built: bool) {
        if !built && self.ends.is_none() {
            self.t = (self.t + dt) % (DRAWS + STANDS + PALES);
            self.light = 1.0 - smoothstep(DRAWS + STANDS, DRAWS + STANDS + PALES, self.t);
            return;
        }
        let (far, u) = (self.far(), (self.t / DRAWS).min(1.0));
        let ends = self.ends.get_or_insert_with(|| {
            let mut ends = Motion::at(far);
            ends.to(1.0, 6.0 * u * (1.0 - u) / DRAWS);
            ends
        });
        if ends.moving() {
            ends.step(dt, &FINISHES, 0.004);
        }
        self.light = (self.light + dt / BACK).min(1.0);
    }
    /// It is another picture with every one of the panel's.
    fn moves(&self) -> bool {
        self.light < 1.0 || self.ends.map_or(self.t < DRAWS, |m| m.moving())
    }
    /// It is built, and all of it is there.
    fn whole(&self) -> bool {
        self.light >= 1.0 && self.ends.is_some_and(|m| m.value > 0.985)
    }
}

pub struct Her {
    x: Motion,
    seen: Motion,
    wait: f32,
    /// How much of what is made there is instead of the ring, and which it is or was last.
    made: Motion,
    what: What,
    /// How far that is seen to be. (It keeps that as it goes: the word that comes knows nothing of it, and the flower was whole for a picture.)
    pub grown: f32,
    /// A flower draws itself again and again instead, until it is `built`.
    pub loops: bool,
    pub built: bool,
    flower: Flower,
    ring: Ring,
}
impl Default for Her {
    fn default() -> Self {
        Her { x: Motion::at(0.0), seen: Motion::at(0.0), wait: 0.0, made: Motion::at(0.0), what: What::App, grown: 0.0, loops: false, built: false, flower: Flower::NEW, ring: Ring::new(POINTS) }
    }
}
impl Her {
    pub fn is(&self) -> bool {
        self.seen.value > 0.0
    }
    pub fn moving(&self) -> bool {
        self.x.moving() || self.seen.moving() || self.wait > 0.0 || self.made.moving()
    }
    /// A flower that draws itself stands there: whether it is another one with every picture, and whether it is whole for good.
    pub fn flower(&self) -> Option<(bool, bool)> {
        (self.loops && self.is() && self.is_flower()).then(|| (self.flower.moves(), self.flower.whole()))
    }
    fn is_flower(&self) -> bool {
        self.what == What::App && self.made.target > 0.5 && self.seen.target > 0.0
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
            self.flower = Flower::NEW;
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
    pub fn step(&mut self, dt: f32, now: f64, voice: f32) {
        self.ring.push(voice);
        self.ring.advance_to(now);
        self.x.step_evenly(dt, &GOES, crate::liquid::PACE);
        self.made.step(dt, &TURNS, 0.004);
        if self.is_flower() && self.made.value >= BEGINS && self.wait <= 0.0 {
            self.flower.step(dt, self.built);
        }
        if self.wait > 0.0 {
            self.wait -= dt;
            return;
        }
        self.seen.step(dt, if self.seen.target > 0.0 { &COMES } else { &LEAVES }, 0.004);
    }
    /// All of it, on black, its middle in the middle of the picture and as far from that as `[right, down]` says (a part of a device pixel). `there`: how much of all of it there is.
    pub fn draw(&self, cv: &mut Canvas, [right, down]: [f32; 2], there: f32, now: f64) {
        let room: Rect = cv.bounds();
        cv.fill(room, BLACK);
        let there = there * self.seen.value.clamp(0.0, 1.0);
        let (cx, cy) = (cv.w as f32 / 2.0 / SCALE + right / SCALE, cv.h as f32 / 2.0 / SCALE + down / SCALE);
        let made = self.made.value.clamp(0.0, 1.0);
        let ink = |k: f32| violet::mix(BLACK, WHITE, there * k) | BLACK;
        let towards = self.made.target > 0.5;
        if made < 0.995 {
            // (towards a flower its dots fall into the seed, at the foot of that; from one it is there as that gets pale)
            if towards && self.what == What::App {
                self.ring.draw_falling(cv, (cx, cy), RING, WHITE, there, 0.42 * FLOWER, smoothstep(0.0, 0.72, made));
            } else {
                self.ring.draw_faint(cv, cx, cy, RING, WHITE, there * (1.0 - smoothstep(0.0, 0.72, made)));
            }
        }
        if made > 0.005 {
            let (side, k) = if self.what == What::App { (FLOWER, if towards { smoothstep(0.35, 0.5, made) } else { smoothstep(0.28, 0.95, made) }) } else { (MADE, smoothstep(0.28, 0.95, made)) };
            // (it comes up to where it is by now)
            let up = if towards && self.what == What::App { smoothstep(0.35, 1.0, made) } else { 1.0 };
            let (far, k) = if self.loops && self.what == What::App { (self.flower.far(), k * self.flower.light) } else { (self.grown * up, k) };
            if ink(k) != BLACK {
                made::small(cv, (cx, cy), side, self.what, far, now, ink(k));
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
        h.draw(&mut cv, [0.0; 2], 1.0, 3.0);
        cv.px.iter().map(|c| c & 255).collect()
    }
    /// From one state into every other, the flower too: there is never nothing there, and from one picture to the next hardly anything is another. It never comes anew.
    #[test]
    fn it_never_cuts() {
        let _look = violet::faceplate::look::hold_worn();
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
                assert!(other < 1.2, "to {sign:?}, picture {i}: {other} of it is another at once");
                was = is;
            }
            assert!(!h.moving() && (h.x() - 300.0 + n as f32).abs() < 0.01);
        }
        h.stands(None, now, 0.0, false);
        (0..20).for_each(|_| step(&mut h, &mut now));
        assert!(!h.is());
    }

    /// While an app is built the flower is drawn in 3.2 s, stands half a second, gets pale in 0.3 and is drawn again; from one picture to the next nothing of it jumps. Built, it is whole in less than a second wherever it was, never goes back,
    /// and stays so.
    #[test]
    fn it_draws_itself_until_it_is_built() {
        let begun = || {
            let mut h = Her { loops: true, ..Her::default() };
            h.stands(Some((Sign::Made(What::App), 300.0)), 0.0, 0.0, false);
            h
        };
        let step = |h: &mut Her| h.step(1.0 / 60.0, 0.0, 0.0);
        let mut h = begun();
        let (mut was, mut wholes, mut starts) = ((0.0, 1.0), 0, 0);
        for i in 0..490 {
            step(&mut h);
            let is = (h.flower.far(), h.flower.light);
            assert!(is.0 >= was.0 && is.0 - was.0 < 0.01 || was.1 < 0.02 && is.0 < 0.01, "{i}: {was:?} to {is:?}");
            assert!((is.1 - was.1).abs() < 0.1 || is.0 < 0.01, "{i}: {was:?} to {is:?}");
            wholes += usize::from(is == (1.0, 1.0));
            starts += usize::from(is.0 < was.0);
            assert!(h.flower().is_some_and(|f| !f.1 && f.0 == (is.0 < 0.9999 || is.1 < 1.0) || is.0 > 0.9999), "{i}: {is:?}");
            was = is;
        }
        assert!(starts == 2 && (58..=62).contains(&wholes), "{starts} times, whole for {wholes}");
        for n in [1, 40, 100, 170, 205, 236, 244] {
            let mut h = begun();
            (0..n).for_each(|_| step(&mut h));
            h.built = true;
            let (mut far, mut light, mut frames) = (h.flower.far(), h.flower.light, 0);
            while h.flower() != Some((false, true)) {
                step(&mut h);
                assert!(h.flower.far() >= far - 1e-4 && h.flower.light >= light && h.flower.far() - far < 0.06, "{n}: {far} to {}", h.flower.far());
                (far, light, frames) = (h.flower.far(), h.flower.light, frames + 1);
                assert!(frames < 75, "{n}");
            }
            (0..60).for_each(|_| step(&mut h));
            assert_eq!(h.flower.far(), 1.0);
        }
    }
}
