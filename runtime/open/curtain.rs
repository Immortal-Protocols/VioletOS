//! A page that goes up into the phone's top edge, or comes out of it (places.rs says which do), is a curtain and no window: the film of
//! how Violet comes down over the glass (apps/open/topedge/src/cloth.rs), run backwards.
//!
//! Its foot is the liquid's one line (system/compositor/belly.rs `TOP`): a tongue with a full round head and wide shoulders, which hangs a
//! little past the glass's foot while the page is whole. Drawn up, it frees the lower corners first, and its tip catches up with the
//! finger over the first of that one's way and then stays under it (app_motion.rs `under`). It leans to the finger a little, and in the end
//! only the drop round the camera is left. What stands on the page goes up with it, a third as fast, and sinks into the page's own ground over
//! the last half of the way.
//!
//! **One number.** How far down its tip is, and how fast that goes: all of the line follows from that. So it is the same line wherever it is
//! caught, no part of it can run past another, and it comes down again the way it went up. (It was a bell under the finger with two sides
//! that went ahead of it. 26 December, the owner: "it's too pointy … when swiping up at the top the line glitches".)
#[path = "../../system/compositor/motion_math.rs"]
#[allow(dead_code)]
mod math;
#[path = "../../system/compositor/belly.rs"]
#[allow(dead_code)]
mod belly;
pub use belly::{Glide, COVERS, GOES_BACK, SIDE};
use belly::{smooth, Belly, TOP};

pub const W: usize = 720;
pub const H: f32 = 1600.0;
const MIDDLE: f32 = W as f32 / 2.0;
/// Device px to a point (belly.rs has points).
const PT: f32 = 2.0;
/// Its tip while the page is whole: so far down that its ends are at the glass's lower corners.
pub const WHOLE: f32 = TOP.all() * PT;
/// The page goes up by this share of what its foot does, all but none of it over the first so many device px: the body comes to rest out of
/// sight, and may arrive at a pace; what stands on the page is seen to, and does it softly.
const SLOWER: f32 = 0.3;
const SOFTLY: f32 = 160.0;
/// So far over its foot (device px) nothing of what stands on the page is left, and from so far on all of it: the body has a clean rim, and no
/// letter is cut by it.
const RIM: (f32, f32) = (16.0, 136.0);
/// Nor does it go up behind the time and the charge: over the first of these rows there is nothing of it, from the second on all.
const BAND: (f32, f32) = (56.0, 150.0);
/// The drop round the camera (apps/open/topedge/src/liquid.rs `REST`): half its width, which its round end has too, how deep it hangs, and how
/// wide it runs out into the glass's edge.
const ROUND: f32 = 28.4;
const DROP: f32 = 72.0;
const RUNS: f32 = 44.0;
/// Under the drop at rest lies no black of ours in the end: what the two have together goes over this last of the way.
const PARTS: f32 = 8.0;

/// Where it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Curtain {
    /// How far down its tip is (device px; nothing of it is there at 0).
    pub tip: f32,
    /// How far that is beside the middle of the glass (points), and how fast it goes (belly.rs `more`).
    pub off: f32,
    pub more: f32,
}

/// How fast it goes `dt` seconds later at this speed (device px a second, either way), as belly.rs counts it. `held`: a hand has it.
pub fn follows(more: f32, speed: f32, dt: f32, held: bool) -> f32 {
    belly::follows(more, speed / PT, dt, held)
}

/// How far outside the drop a point is, `aside` its middle and `y` down (negative: in it).
fn outside(aside: f32, y: f32) -> f32 {
    let under = y - (DROP - ROUND);
    if under <= 0.0 { aside - ROUND } else { math::sqrtf(aside * aside + under * under) - ROUND }
}

/// How deep the black is that a line `y` deep and the drop have together, `aside` the drop's middle: they flow into each other as the glass's
/// edge and the drop do at rest (liquid.rs `smin`), and with the line in the edge it is the drop.
fn together(y: f32, aside: f32) -> f32 {
    let past = |at: f32| {
        let (a, b) = (at - y, outside(aside, at));
        let (least, d) = if a < b { (a, b - a) } else { (b, a - b) };
        let h = ((RUNS - d) / RUNS).max(0.0);
        least - h * h * h * RUNS / 6.0
    };
    // (it only gets further out on the way down: halved, to a fiftieth of a pixel)
    let (mut within, mut out) = (y, y.max(DROP) + RUNS / 4.0);
    for _ in 0..13 {
        let at = (within + out) / 2.0;
        if past(at) <= 0.0 { within = at } else { out = at }
    }
    within
}

impl Curtain {
    /// Its tip at row `tip`, a finger holding it at the column `finger`, or having let it go there.
    pub fn at(finger: f32, tip: f32, more: f32) -> Curtain {
        let tip = tip.clamp(0.0, WHOLE);
        Curtain { tip, off: TOP.lean((finger - MIDDLE) / PT) * TOP.free(tip / PT), more }
    }

    fn belly(&self) -> Belly {
        Belly { tip: self.tip / PT, off: self.off, more: self.more }
    }

    /// All of the glass is under it: the page is whole.
    pub fn whole(&self) -> bool {
        TOP.ends(&self.belly()) * PT >= H - 0.01
    }

    /// The column its tip stands at.
    pub fn middle(&self) -> f32 {
        MIDDLE + self.off * PT
    }

    /// How far down it hangs at `across` (device px from the left).
    pub fn deep(&self, across: f32) -> f32 {
        TOP.at(&self.belly(), across / PT) * PT
    }

    /// The line itself: how deep it is at the middle of every column, and how much of a depth is a distance there. `drop`: the curtain is as
    /// black as the drop round the camera, and the drop is there: they flow into each other. (The drop itself is Display's.)
    pub fn line(&self, drop: bool, out: &mut [[f32; 2]]) {
        let body = TOP.line(&self.belly());
        let much = if drop && self.meets() { smooth(0.0, PARTS, self.tip) } else { 0.0 };
        for (x, o) in out.iter_mut().enumerate() {
            let at = x as f32 + 0.5;
            let (y, aside) = (body.at(at / PT) * PT, (at - MIDDLE).abs());
            o[0] = if much > 0.0 && aside < ROUND + RUNS { y + (together(y, aside) - y) * much } else { y };
        }
        let n = out.len();
        for x in 0..n {
            let (a, b) = (x.max(1) - 1, (x + 1).min(n - 1));
            let slope = (out[b][0] - out[a][0]) / (b - a).max(1) as f32;
            out[x][1] = 1.0 / math::sqrtf(1.0 + slope * slope);
        }
    }

    /// It is so far up that the drop looks out of it, or soon will.
    fn meets(&self) -> bool {
        self.tip > 0.0 && self.tip < DROP + RUNS
    }

    /// The deepest `line` goes.
    pub fn low(&self, drop: bool) -> f32 {
        if drop && self.meets() { self.tip.max(DROP) + RUNS / 6.0 } else { self.tip }
    }

    /// How many rows what stands on the page has gone up. (Whole ones: between two its letters would be soft. Under its own foot the body is
    /// the page's ground.)
    pub fn up(&self) -> usize {
        let gone = (WHOLE - self.tip).max(0.0);
        (gone * gone / (gone + SOFTLY) * SLOWER + 0.5) as usize
    }

    /// How much of what stands on it is there yet, the rest is its ground: 1 to 0.
    pub fn page(&self) -> f32 {
        smooth(0.0, H / 2.0, self.tip)
    }

    /// And how much of its ground lies over it `over` its foot (device px): it sinks into the rim. (Whole, the page has none.)
    pub fn rim(&self, over: f32) -> f32 {
        (1.0 - smooth(RIM.0, RIM.1, over)) * self.under_way()
    }
    /// The same in row `y` of the glass, under the time and the charge.
    pub fn band(&self, y: f32) -> f32 {
        (1.0 - smooth(BAND.0, BAND.1, y)) * self.under_way()
    }
    /// (Neither is there at once: the page has them as it sets out, softly.)
    fn under_way(&self) -> f32 {
        smooth(0.0, 2.0 * RIM.1, WHOLE - self.tip)
    }
    /// From so far over its foot on there is none.
    pub const CLEAR: f32 = RIM.1;
}

#[cfg(test)]
mod tests {
    extern crate alloc;
    use super::*;
    use alloc::vec;
    use alloc::vec::Vec;

    fn line(c: &Curtain) -> Vec<f32> {
        let mut l = vec![[0.0; 2]; W];
        c.line(false, &mut l);
        l.into_iter().map(|p| p[0]).collect()
    }
    const FINGERS: [f32; 6] = [0.0, 60.0, 200.0, 360.0, 590.0, 719.0];

    /// The law (belly.rs has the shape's own): everywhere on its way, under any finger and at any speed, its foot is that body's line and no other;
    /// it leans to the finger by no more than 24 points; and from one place to the next no part of it goes back, or much further than its tip does.
    /// (The page's round corners at the glass's sides come and go faster.)
    #[test]
    fn its_foot_is_the_liquids_one_line_wherever_it_is() {
        for finger in FINGERS {
            for more in [0.0, 8.0, 19.0] {
                let mut was: Option<Vec<f32>> = None;
                for tip in (0..=WHOLE as i32).rev() {
                    let c = Curtain::at(finger, tip as f32, more);
                    let l = line(&c);
                    let b = Belly { tip: tip as f32 / PT, off: TOP.lean((finger - MIDDLE) / PT) * TOP.free(tip as f32 / PT), more };
                    for (x, y) in l.iter().enumerate().step_by(7) {
                        assert_eq!(*y, TOP.at(&b, (x as f32 + 0.5) / PT) * PT, "{finger} {more} {tip}: column {x}");
                    }
                    assert!((c.middle() - MIDDLE).abs() <= 24.0 * PT, "never a tip under a finger at the side: {}", c.middle());
                    if let Some(was) = was {
                        let most = |x: usize| if !(112..W - 112).contains(&x) { 7.4 } else { 2.4 };
                        assert!(was.iter().zip(&l).enumerate().all(|(x, (a, b))| a - b > -0.02 && a - b < most(x)), "{finger} {more} {tip}");
                    }
                    was = Some(l);
                }
            }
        }
    }

    /// Whole, its line is outside the glass and touches it at the lower corners: those come free first. In the edge there is nothing of it.
    #[test]
    fn it_begins_as_the_whole_page_and_frees_its_lower_corners_first() {
        for finger in FINGERS {
            let c = Curtain::at(finger, WHOLE, 0.0);
            assert_eq!((c.up(), c.page()), (0, 1.0));
            assert!(line(&Curtain::at(finger, 0.0, 0.0)).iter().all(|y| *y == 0.0), "and ends as nothing");
            assert_eq!(Curtain::at(finger, 0.0, 0.0).page(), 0.0);
        }
        let whole = Curtain::at(360.0, WHOLE, 0.0);
        assert!(whole.whole() && line(&whole).iter().all(|y| *y >= H - 0.6), "{:?}", line(&whole)[0]);
        // (leaning, one of the corners is freed by a few pixels at the first of the way)
        let c = Curtain::at(360.0, WHOLE - 60.0, 0.0);
        let l = line(&c);
        // (the page under it has round corners: it is free a little beside the glass's sides first)
        assert!(!c.whole() && l[90] < H - 14.0 && l[W - 91] < H - 14.0 && l[360] > H, "{} {} {}", l[90], l[360], l[W - 91]);
    }

    #[test]
    fn what_stands_on_it_goes_up_slower_and_sinks_over_the_last_half() {
        let at = |tip: f32| Curtain::at(360.0, tip, 0.0);
        assert!((0..=1600).all(|t| at(t as f32).page() >= at((t - 1).max(0) as f32).page()));
        assert_eq!((at(1600.0).page(), at(800.0).page(), at(400.0).page(), at(0.0).page()), (1.0, 1.0, 0.5, 0.0));
        // a third as fast as its foot, all but, and from rest: as the last twenty pixels of the way are taken in one picture, it moves by one
        assert!((at(WHOLE - 900.0).up() - at(WHOLE - 800.0).up()) as i32 >= 28 && at(WHOLE - 20.0).up() <= 1, "{}", at(WHOLE - 20.0).up());
        assert!((1..400).all(|d| at(WHOLE - d as f32 * 4.0).up() - at(WHOLE - d as f32 * 4.0 + 4.0).up() <= 2));
        assert!((1..=WHOLE as i32).all(|t| at(t as f32).up() <= at((t - 1) as f32).up()), "only up");
    }

    /// What stands on it is not cut by its foot: it is gone a little before that, all of it is there a finger's breadth further up, and at the
    /// first of the way nothing of that is seen to begin.
    #[test]
    fn what_stands_on_it_sinks_into_its_rim() {
        let at = |tip: f32| Curtain::at(360.0, tip, 0.0);
        assert!((0..200).all(|d| at(WHOLE).rim(d as f32) == 0.0), "whole, it is the page");
        for tip in [1200.0, 700.0, 300.0] {
            assert_eq!((at(tip).rim(0.0), at(tip).rim(12.0), at(tip).rim(Curtain::CLEAR)), (1.0, 1.0, 0.0));
            assert!((0..140).all(|d| { let by = at(tip).rim(d as f32) - at(tip).rim(d as f32 + 1.0); (0.0..0.014).contains(&by) }), "softly");
        }
        assert!((0..200).all(|w| at(WHOLE - w as f32 - 1.0).rim(0.0) - at(WHOLE - w as f32).rim(0.0) < 0.006), "and not at once");
        // nor does it stand behind the time
        assert_eq!((at(WHOLE).band(20.0), at(900.0).band(20.0), at(900.0).band(200.0)), (0.0, 1.0, 0.0));
    }

    /// The drop at rest, as Display has it (system/compositor/drop.alpha): how deep each column of its right half is.
    fn at_rest() -> Vec<f32> {
        let table = include_bytes!("../../system/compositor/drop.alpha");
        (0..112).map(|x| (0..72).map(|y| f32::from(table[y * 112 + x]) / 255.0).sum()).collect()
    }

    /// Black as the drop, it runs into it without a corner; and as it goes into the edge what is seen of the two becomes the drop at rest, with
    /// nothing of ours left under it.
    #[test]
    fn black_flows_into_the_drop() {
        let rest = at_rest();
        // with the line in the edge the two are the drop itself
        for (x, r) in rest.iter().enumerate() {
            let is = together(0.0, x as f32 + 0.5);
            // (its side stands upright: there a column is only partly in it)
            assert!((is - r).abs() < 0.8 || (27..30).contains(&x), "{x}: {is} for {r}");
        }
        let mut l = vec![[0.0; 2]; W];
        let mut was: Option<Vec<f32>> = None;
        for tip in (1..=140).rev() {
            let c = Curtain::at(360.0, tip as f32, 0.0);
            c.line(true, &mut l);
            let bare = line(&c);
            assert!(l.iter().zip(&bare).all(|(p, y)| p[0] >= *y - 0.02 && p[0] <= c.low(true) + 0.01), "{tip}: nothing is taken from it");
            let seen: Vec<f32> = (0..W).map(|x| { let r = rest.get((x as f32 + 0.5 - MIDDLE).abs() as usize).copied().unwrap_or(0.0); l[x][0].max(r) }).collect();
            // it is a way, not a jump: no column of it goes much further than the tip does
            if let Some(was) = was {
                assert!(was.iter().zip(&seen).all(|(a, b)| a - b < 4.0 && a - b > -0.3), "{tip}");
            }
            // from the side to the middle it only gets deeper, and turns into the drop's upright side over a finger's breadth and not in a point:
            // nowhere by more than a third of a right angle from one pixel of its length to the next
            for x in 112..330 {
                assert!(seen[x] >= seen[x - 1] - 0.3, "{tip}: {x}");
                let turn = (seen[x + 1] - seen[x]).atan() - (seen[x] - seen[x - 1]).atan();
                let long = (1.0 + (seen[x + 1] - seen[x - 1]).powi(2) / 4.0).sqrt();
                assert!(turn.abs() / long < 0.35, "{tip}: a corner at {x}: {turn}");
            }
            was = Some(seen);
        }
        Curtain::at(360.0, 0.0, 0.0).line(true, &mut l);
        assert!(l.iter().all(|p| p[0] == 0.0));
        // and all but nothing before that
        Curtain::at(360.0, 0.2, 0.0).line(true, &mut l);
        assert!(l.iter().all(|p| p[0] < 0.4), "{:?}", l[360]);
    }
}
