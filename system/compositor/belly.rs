//! The liquid's one shape, for everything that comes out of an edge of the glass and goes back into it: what is pulled down from the top
//! (apps/open/topedge/src/cloth.rs), a page that goes up again (runtime/open/curtain.rs) and Violet from the right side (droplet.rs). All three
//! read this file, so it is the same liquid everywhere (companion/mac/taste/os-store/v17/belly17.js draws it too).
//!
//! It is something one takes hold of. A tongue comes out of the edge with a full round head; from its two sides wide shoulders run off to both
//! ends of the edge, and the page under it keeps its round corners. It forms as it is pulled. When the hand holds still it settles: the
//! shoulders come after, and what is left is a calm wide hill (437 of the canvas, which is the control center's edge). (26 December 2026, the
//! owner, of one big arc from side to side: "I don't want it to feel like a big circle, I want it more organic, neat, liquid, satisfying";
//! of 437: "is good"; before that, of a bell in a straight line: "too point, not enough falloff".)
//!
//! **One number says where it is:** how far the tip of its head is from the edge (`tip`). Two small ones make it liquid: where it stands beside the
//! middle (`off`: one flank is steeper then, and one shoulder lower), and how fast it goes (`more`: how much of a tongue it is).
//!
//! Points everywhere (360 by 800), and nothing that needs more than arithmetic: Display and the runtime have no standard library.

/// An edge of the glass and the liquid that comes out of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edge {
    /// Half the edge, and how deep the glass is from there.
    pub half: f32,
    pub depth: f32,
    /// How long the tongue is and half its width: calm, and pulled.
    pub calm: (f32, f32),
    pub pulled: (f32, f32),
    /// With which share of that width it begins, and from how far in on it has all of it.
    pub first: (f32, f32),
    /// Beside the middle: by how much one flank is steeper, and one shoulder lower.
    pub skew: f32,
    pub tilt: f32,
    /// How far its shoulders fall off to the ends of the edge.
    pub bows: f32,
    /// How wide it runs out into the edge where it does not reach the edge's ends yet.
    pub runs: f32,
    /// How far its tip goes aside with a finger, at the most, and how far a finger has to be aside for most of that: from the top it only leans
    /// to it (the drop round the camera is its middle), at the side it comes out where the finger is, all but.
    pub leans: (f32, f32),
    pub pace: Pace,
}
/// How a tongue comes and goes with the speed of what it hangs on: at so much of it (`more`) half of the tongue is there; and over so many seconds it
/// forms, settles in a hand that holds still, and settles once it is let go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pace {
    pub half: f32,
    pub forms: f32,
    pub settles: (f32, f32),
}
/// It forms with the hand (at 200 points a second half of it is there), and settles as something thick does.
const WITH_THE_HAND: Pace = Pace { half: 2.2, forms: 0.11, settles: (0.17, 0.08) };
pub const TOP: Edge = Edge { half: 180.0, depth: 800.0, calm: (54.0, 176.0), pulled: (140.0, 200.0), first: (0.62, 170.0), skew: 2.0, tilt: 110.0, bows: 10.0, runs: 26.0, leans: (24.0, 90.0), pace: WITH_THE_HAND };
/// The edge of the control center (552 of the canvas): the same calm hill, but its tongue is short, hardly leans, and takes its time. (26 December 2026, the owner, of the
/// first: "good, but let's make that a bit smoother, still feels very fast and hectic".)
pub const HILL: Edge = Edge { pulled: (92.0, 188.0), skew: 1.2, tilt: 60.0, pace: Pace { half: 3.2, forms: 0.20, settles: (0.30, 0.22) }, ..TOP };
/// From the right side. (The edge is more than twice as long.)
pub const SIDE: Edge = Edge { half: 400.0, depth: 360.0, calm: (70.0, 330.0), pulled: (124.0, 340.0), first: (0.5, 200.0), skew: 0.6, tilt: 60.0, bows: 34.0, runs: 26.0, leans: (3000.0, 6000.0), pace: WITH_THE_HAND };

/// How full the head is: 0 as round as a cosine, and flatter from there.
const FULL: f32 = 0.16;
/// The page's corners under it: the glass's own, and what they grow to as it comes in.
const CORNER: (f32, f32) = (39.0, 54.0);

/// Violet from the right side, as Display has her (droplet.rs) and as the runtime has to know it (app_motion.rs `Lip`: when all of the glass is
/// black again, and her page may be put there): all of the glass is under the black from this share of her way on, the rest is out of sight; and
/// how quick she goes back, over the glass again or into the edge (`Glide`).
pub const COVERS: f32 = 0.86;
pub const GOES_BACK: f32 = 15.0;

/// How fast it goes, as one small number (`more`): this share of a second's way, at the most so much.
const BEHIND: (f32, f32) = (0.012, 20.0);

/// Where it is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Belly {
    pub tip: f32,
    pub off: f32,
    pub more: f32,
}

/// From nothing to all of it, soft at both ends.
pub fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn mix(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}
fn size(v: f32) -> f32 {
    if v < 0.0 { -v } else { v }
}
/// The larger of two, and where they are nearly the same a little more than both: two bodies that touch are one, without a crease. `k`: over
/// which difference.
pub fn smax(a: f32, b: f32, k: f32) -> f32 {
    let most = if a > b { a } else { b };
    if k <= 0.0 {
        return most;
    }
    let h = ((k - size(a - b)) / k).max(0.0);
    most + h * h * h * k / 6.0
}
/// How fast it goes (points a second, either way), as `more`.
pub fn behind(speed: f32) -> f32 {
    let x = size(speed) * BEHIND.0;
    // (softly up to the most, never over it)
    BEHIND.1 * x / (BEHIND.1 + x)
}
/// What `more` is `dt` seconds later, at this speed: soon with it, and back softly. `held`: a hand has it.
pub fn follows(more: f32, speed: f32, dt: f32, held: bool) -> f32 {
    WITH_THE_HAND.follows(more, speed, dt, held)
}
impl Pace {
    pub fn follows(&self, more: f32, speed: f32, dt: f32, held: bool) -> f32 {
        let to = behind(speed);
        let now = more + (to - more) * (1.0 - falls(dt / if to > more { self.forms } else if held { self.settles.0 } else { self.settles.1 }));
        if to == 0.0 && now < 0.03 { 0.0 } else { now }
    }
    /// How much of a tongue it is, 0 to 1.
    pub fn pull(&self, more: f32) -> f32 {
        let q = more / self.half * (more / self.half);
        q / (1.0 + q)
    }
}
/// A hill 1 high, from -1 to 1: round and full at its head, and flat where it ends.
fn hill(u: f32) -> f32 {
    let u = size(u);
    if u >= 1.0 {
        return 0.0;
    }
    // (half a turn of a cosine: the square of a sine)
    let x = (1.0 - u * (1.0 - FULL * (1.0 - u * u))) * core::f32::consts::FRAC_PI_2;
    let q = x * x;
    let s = x * (1.0 - q / 6.0 * (1.0 - q / 20.0 * (1.0 - q / 42.0 * (1.0 - q / 72.0))));
    s * s
}

/// The corner of a page, 1 by 1: how far down its edge is at every 128th of the way out to its side (|x|^2.4 + |y|^2.4 = 1, as all corners of the
/// system). Worked out as the system is built.
const ROUND: [f32; 129] = {
    // (the root of `of`^`over`: what to the power of `root` is that)
    const fn root(of: f64, over: usize, root: usize) -> f64 {
        const fn power(x: f64, n: usize) -> f64 {
            let (mut p, mut i) = (1.0, 0);
            while i < n {
                p *= x;
                i += 1;
            }
            p
        }
        let (want, mut a, mut b, mut i) = (power(of, over), 0.0, 1.0, 0);
        while i < 50 {
            let m = 0.5 * (a + b);
            if power(m, root) < want { a = m } else { b = m }
            i += 1;
        }
        0.5 * (a + b)
    }
    let (mut out, mut i) = ([0.0; 129], 0);
    while i < 129 {
        out[i] = (1.0 - root(1.0 - root(i as f64 / 128.0, 12, 5), 5, 12)) as f32;
        i += 1;
    }
    out
};
/// How much further down the page begins `x` inside its corner of size `r` (0: where the corner begins).
fn round(x: f32, r: f32) -> f32 {
    // (at the very side it would be a wall, for a pixel nobody sees: the last of it is a slope)
    let far = (x / r).clamp(0.0, 1.0);
    let t = far.min(0.97) * 128.0;
    let i = (t as usize).min(127);
    r * (mix(ROUND[i], ROUND[i + 1], t - i as f32) + 4.0 * (far - 0.97).max(0.0))
}

impl Edge {
    /// All of the glass is under it from here on, when it is calm.
    pub const fn all(&self) -> f32 {
        self.depth + self.calm.0 + self.bows + 6.0
    }
    /// How far it leans for a finger so far beside the middle.
    pub fn lean(&self, aside: f32) -> f32 {
        self.leans.0 * aside / (self.leans.1 * 0.5 + size(aside))
    }
    /// 1, and nothing any more once all of the glass is under it: near the other side it gets calm and stands in the middle again, so that its
    /// shoulders catch up and both ends of the edge are under it together.
    pub fn free(&self, tip: f32) -> f32 {
        1.0 - smooth(0.6 * self.depth, self.all(), tip)
    }
    /// How much of a tongue it is, 0 to 1.
    fn pull(&self, b: &Belly) -> f32 {
        self.pace.pull(b.more) * self.free(b.tip)
    }
    /// How long the tongue would be, wherever its tip is, as long as nothing under it makes it calm (`free`); and `more` of one so long.
    pub fn tongue(&self, more: f32) -> f32 {
        mix(self.calm.0, self.pulled.0, self.pace.pull(more))
    }
    pub fn more_of(&self, tongue: f32) -> f32 {
        let k = ((tongue - self.calm.0) / (self.pulled.0 - self.calm.0)).clamp(0.0, 0.98);
        self.pace.half * root(k / (1.0 - k))
    }
    /// How long the tongue is: all of what there is at first, and then the shoulders come too.
    pub fn long(&self, b: &Belly) -> f32 {
        -smax(-b.tip, -mix(self.calm.0, self.pulled.0, self.pull(b)), 60.0)
    }
    /// How far in the shoulders are, at least, anywhere (less than nothing: they are not there yet).
    pub fn ends(&self, b: &Belly) -> f32 {
        let aside = size(b.off) / self.half;
        b.tip - self.long(b) - self.bows * (1.0 + aside) * (1.0 + aside) - self.tilt * aside
    }
    /// Half its width on the side of the edge's beginning, and on the other.
    fn flanks(&self, b: &Belly) -> (f32, f32) {
        let wide = mix(self.calm.1, self.pulled.1, self.pull(b)) * mix(self.first.0, 1.0, smooth(0.0, self.first.1, b.tip));
        let k = self.skew * b.off / self.half;
        ((wide * (1.0 + k)).max(40.0), (wide * (1.0 - k)).max(40.0))
    }
    /// From where to where along the edge there is anything of it.
    pub fn reach(&self, b: &Belly) -> (f32, f32) {
        let (at, (before, after)) = (self.half + b.off, self.flanks(b));
        if b.tip <= 0.0 {
            (at, at)
        } else if b.tip - self.long(b) > 0.0 {
            (0.0, 2.0 * self.half)
        } else {
            ((at - before).max(0.0), (at + after).min(2.0 * self.half))
        }
    }
    /// How far in it is at `along`, from the edge's beginning.
    pub fn at(&self, b: &Belly, along: f32) -> f32 {
        self.line(b).at(along)
    }
    /// How much less far in its line is at `along` than its tip is (without the page's corners): for the hand that is there.
    pub fn hangs(&self, b: &Belly, along: f32) -> f32 {
        (b.tip - self.line(b).body(along)).max(0.0)
    }
    /// The same for many places: what does not change from one to the next is worked out once.
    pub fn line(&self, b: &Belly) -> Line {
        let long = self.long(b);
        let base = b.tip - long;
        let (before, after) = self.flanks(b);
        Line {
            edge: *self,
            tip: b.tip,
            middle: self.half + b.off,
            aside: b.off / self.half,
            wide: (1.0 / before, 1.0 / after),
            long,
            base,
            there: smooth(0.0, 90.0, base),
            runs: self.runs.min(b.tip * 0.8),
            dry: self.runs.min(b.tip * 0.8) * (1.0 - smooth(0.0, 40.0, base)),
            corner: mix(CORNER.0, CORNER.1, smooth(0.0, 60.0, base)),
            round: smooth(0.0, 14.0, base),
        }
    }
}

/// Its line at one moment (`Edge::line`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    edge: Edge,
    pub tip: f32,
    middle: f32,
    aside: f32,
    wide: (f32, f32),
    long: f32,
    base: f32,
    there: f32,
    runs: f32,
    /// (the edge beside it stays bare until the shoulders come)
    dry: f32,
    corner: f32,
    round: f32,
}
impl Line {
    /// Nothing of it is there.
    pub const NONE: Line = Line { edge: SIDE, tip: 0.0, middle: 0.0, aside: 0.0, wide: (0.0, 0.0), long: 0.0, base: 0.0, there: 0.0, runs: 0.0, dry: 0.0, corner: 0.0, round: 0.0 };
    fn hill(&self, along: f32) -> f32 {
        let v = along - self.middle;
        hill(v * if v > 0.0 { self.wide.1 } else { self.wide.0 })
    }
    pub fn at(&self, along: f32) -> f32 {
        if self.tip <= 0.0 {
            return 0.0;
        }
        self.body(along) + self.round * round(size(along - self.edge.half) - (self.edge.half - self.corner), self.corner)
    }
    /// The same without the page's corners.
    fn body(&self, along: f32) -> f32 {
        let (e, h) = (&self.edge, self.hill(along));
        let u = (along - self.middle) / e.half;
        // (a sine, near enough where it is wanted: from one shoulder to the other)
        let s = (1.2 * u).clamp(-1.4, 1.4);
        let s = s * (1.0 - s * s / 6.0 * (1.0 - s * s / 20.0));
        let shoulder = self.base - (1.0 - h) * (self.dry + self.there * (e.bows * u * u - e.tilt * self.aside * s));
        smax(shoulder + self.long * h, 0.0, self.runs).max(0.0)
    }
}

/// How it goes by itself, from wherever it is at whatever speed, to where it is to be. It sets off as softly as it arrives: its place, its
/// speed and its push all go on without a break from what they were, and it does not go past where it goes. (Three poles in one place: a
/// spring that does not swing has two, and all of its push is there in the first frame.) Exact, so it does not matter how long a frame is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glide {
    pub to: f32,
    /// Points a second, and what changes that.
    pub speed: f32,
    pub push: f32,
    quick: f32,
}
impl Glide {
    /// The quickest it is ever: whoever throws it faster than that has it stop short.
    const QUICKEST: f32 = 46.0;
    /// Let go while it goes away from there it goes on no faster than this: it gives a finger's breadth, and turns round.
    const AWAY: f32 = 650.0;
    /// `quick`: after six of these it is all but there (1 / s). Thrown faster than that can stop, it is quicker.
    pub fn new(from: f32, to: f32, speed: f32, push: f32, quick: f32) -> Glide {
        let (way, fast) = (to - from, if speed < 0.0 { -speed } else { speed });
        let far = (if way < 0.0 { -way } else { way }).max(1.0);
        let towards = speed * way > 0.0;
        let quick = quick.max(if towards { 2.0 * fast / far } else { fast.min(Self::AWAY) / 18.0 }).min(Self::QUICKEST);
        let most = if towards { 0.5 * quick * far } else { Self::AWAY };
        Glide { to, speed: speed.clamp(-most, most), push, quick }
    }
    /// `dt` seconds later: where it is.
    pub fn step(&mut self, at: f32, dt: f32) -> f32 {
        let (w, y) = (self.quick, at - self.to);
        let (b, c) = (self.speed + w * y, 0.5 * (self.push + 2.0 * w * self.speed + w * w * y));
        let e = falls(w * dt);
        let (p, q) = (y + (b + c * dt) * dt, b + 2.0 * c * dt);
        self.speed = e * (q - w * p);
        self.push = e * (2.0 * c - 2.0 * w * q + w * w * p);
        self.to + e * p
    }
    /// Nobody would see the rest of its way.
    pub fn over(&self, at: f32) -> bool {
        (at - self.to).abs() < 0.03 && self.speed.abs() < 1.0
    }
}
/// The root of an x from 0 up.
fn root(x: f32) -> f32 {
    if x < 1e-6 {
        return 0.0;
    }
    // (from a guess at half its exponent three steps of Newton's)
    let mut r = f32::from_bits((x.to_bits() >> 1) + 0x1fc0_0000);
    for _ in 0..3 {
        r = 0.5 * (r + x / r);
    }
    r
}
/// e to the -x, for an x from 0 up.
fn falls(x: f32) -> f32 {
    // (halved until it is small, then five terms, and squared back)
    let (mut x, mut n) = (x, 0);
    while x > 0.25 {
        x *= 0.5;
        n += 1;
    }
    let mut e = 1.0 / (1.0 + x * (1.0 + x * (0.5 + x * (1.0 / 6.0 + x * (1.0 / 24.0 + x / 120.0)))));
    while n > 0 {
        e *= e;
        n -= 1;
    }
    e
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::vec::Vec;

    fn line(e: &Edge, b: &Belly) -> Vec<f32> {
        (0..=(e.half * 2.0) as usize).map(|a| e.at(b, a as f32)).collect()
    }

    /// A tongue of any length has its own `more`, and back.
    #[test]
    fn a_tongue_says_how_fast_it_is() {
        for e in [TOP, HILL, SIDE] {
            for i in 0..=19 {
                let more = i as f32;
                assert!((e.more_of(e.tongue(more)) - more).abs() < 0.02 * more + 0.01 || more > 14.0, "{more}: {}", e.more_of(e.tongue(more)));
            }
        }
        assert!((0..400).map(|i| i as f32 * 0.37).all(|x| (root(x) - x.sqrt()).abs() < 1e-3));
    }

    /// Wherever it is, however fast and wherever the finger: its head is where it is told and round, never a point and never flat; from there it only
    /// gets less until the shoulders, and it has no corner anywhere but the page's own round ones.
    #[test]
    fn it_is_a_liquid_with_a_full_head_wherever_it_is() {
        for e in [TOP, HILL, SIDE] {
            for tip in 1..=(e.all() as i32) {
                for (aside, speed) in [(0.0, 0.0), (0.0, 700.0), (e.half, 1800.0), (-e.half, 6000.0)] {
                    let b = Belly { tip: tip as f32, off: e.lean(aside), more: behind(speed) };
                    let (l, low) = (line(&e, &b), (e.half + b.off).round() as usize);
                    assert!((l[low] - b.tip).abs() < 0.3, "{tip} {speed}: its head {} is not where it is told", l[low]);
                    // (as far as the page's corners)
                    let inside = CORNER.1 as usize + 1..l.len() - CORNER.1 as usize - 1;
                    for i in inside.clone() {
                        let up = if i <= low { l[i] - l[i - 1] } else { l[i - 1] - l[i] };
                        assert!(up > -0.12, "{tip} {speed}: it turns round at {i}: {up}");
                        assert!(up < 1.75, "{tip} {speed}: it is as steep as a wall at {i}: {up}");
                        assert!((l[i + 1] - 2.0 * l[i] + l[i - 1]).abs() < 0.1, "{tip} {speed}: a corner at {i}");
                    }
                    // the head: over 40 points about as round as a circle of 45 to 400 points (the bell that was "too point" had 25)
                    let falls = l[low] - 0.5 * (l[low - 20] + l[low + 20]);
                    let round = 200.0 / falls.max(0.01);
                    assert!(round > 45.0, "{tip} {speed}: a point, {round}");
                }
            }
        }
    }

    /// It is no arc from side to side: between its head and its shoulders it turns from the one way of bending into the other, on both sides, calm and
    /// pulled. And pulled there is more of it to hold than when it is calm.
    #[test]
    fn it_has_shoulders() {
        for (e, tips) in [(TOP, [160, 322, 520]), (SIDE, [120, 200, 280])] {
            for tip in tips {
                let hangs = |speed: f32| {
                    let b = Belly { tip: tip as f32, off: 0.0, more: behind(speed) };
                    let (l, mid) = (line(&e, &b), e.half as usize);
                    let bend = |i: usize| l[i + 4] - 2.0 * l[i] + l[i - 4];
                    // (from the top the page's own corners are part of them)
                    let end = mid - 6;
                    assert!(bend(mid) < -0.02 && (1..end).any(|d| bend(mid - d) > 0.01) && (1..end).any(|d| bend(mid + d) > 0.01), "{tip} at {speed}");
                    b.tip - (b.tip - e.long(&b))
                };
                assert!(hangs(900.0) > 1.3 * hangs(0.0), "{tip}");
            }
        }
    }

    /// As it goes in every place on it goes in, none goes back; and all of the glass is under it at the end.
    #[test]
    fn it_only_gets_more_as_it_comes() {
        for e in [TOP, HILL, SIDE] {
            for speed in [0.0, 300.0, 2000.0] {
                let at = |tip: f32| line(&e, &Belly { tip, off: 0.0, more: behind(speed) });
                let mut was = at(0.0);
                assert!(was.iter().all(|y| *y == 0.0));
                for n in 1..=(e.all() as usize * 2) {
                    let now = at(n as f32 / 2.0);
                    for (i, (a, b)) in was.iter().zip(&now).enumerate() {
                        // (the page's corners come in the first moments of the shoulders)
                        let most = if i < 56 || i + 56 > was.len() { 3.6 } else { 1.2 };
                        assert!((-0.02..most).contains(&(b - a)), "{n} {speed} at {i}: {a} to {b}");
                    }
                    was = now;
                }
                if speed == 0.0 {
                    assert!(was.iter().all(|y| *y >= e.depth) && e.ends(&Belly { tip: e.all(), ..Belly::default() }) >= e.depth, "all of the glass");
                }
            }
        }
    }

    /// The canvas draws the same (v17/belly17.js: `at17`, with the phone's glass; the hill is v20/top20.js's `HILL20`).
    #[test]
    fn it_is_the_one_on_the_canvas() {
        for (e, tip, off, speed, at) in [
            (TOP, 60.0, 0.0, 500.0, [(7.0, 0.00), (54.0, 0.02), (108.0, 24.38), (162.0, 57.62), (216.0, 50.57), (288.0, 1.22), (353.0, 0.00)]),
            (TOP, 160.0, 14.0, 700.0, [(7.0, 56.56), (54.0, 80.73), (108.0, 127.81), (162.0, 155.45), (216.0, 156.00), (288.0, 93.57), (353.0, 47.34)]),
            (TOP, 322.0, 0.0, 0.0, [(7.0, 280.91), (54.0, 278.36), (108.0, 306.46), (162.0, 321.02), (216.0, 318.07), (288.0, 288.48), (353.0, 280.91)]),
            (TOP, 540.0, -20.0, 900.0, [(7.0, 437.95), (54.0, 453.11), (108.0, 515.67), (162.0, 539.98), (216.0, 527.58), (288.0, 475.43), (353.0, 432.22)]),
            (HILL, 60.0, 0.0, 500.0, [(7.0, 1.59), (54.0, 0.03), (108.0, 21.90), (162.0, 57.42), (216.0, 49.81), (288.0, 0.78), (353.0, 1.59)]),
            (HILL, 160.0, 14.0, 700.0, [(7.0, 86.50), (54.0, 94.49), (108.0, 133.45), (162.0, 156.31), (216.0, 157.51), (288.0, 118.28), (353.0, 96.06)]),
            (HILL, 322.0, 0.0, 0.0, [(7.0, 280.91), (54.0, 278.36), (108.0, 306.46), (162.0, 321.02), (216.0, 318.07), (288.0, 288.48), (353.0, 280.91)]),
            (HILL, 540.0, -20.0, 900.0, [(7.0, 477.86), (54.0, 485.89), (108.0, 525.39), (162.0, 539.99), (216.0, 529.42), (288.0, 486.18), (353.0, 463.40)]),
            (SIDE, 70.0, -100.0, 500.0, [(16.0, 0.00), (120.0, 0.00), (240.0, 52.73), (360.0, 60.45), (480.0, 3.45), (640.0, 0.00), (784.0, 0.00)]),
            (SIDE, 200.0, -60.0, 700.0, [(16.0, 79.26), (120.0, 109.94), (240.0, 179.10), (360.0, 199.40), (480.0, 169.76), (640.0, 75.04), (784.0, 44.19)]),
            (SIDE, 340.0, 0.0, 200.0, [(16.0, 236.34), (120.0, 249.04), (240.0, 306.28), (360.0, 337.89), (480.0, 331.54), (640.0, 268.14), (784.0, 236.34)]),
        ] {
            let b = Belly { tip, off, more: behind(speed) };
            for (s, want) in at {
                assert!((e.at(&b, s) - want).abs() < 0.25, "{tip} at {s}: {} for {want}", e.at(&b, s));
            }
        }
    }

    /// It forms with the hand and settles when that holds still, softly, and is calm again; the control center's takes its time with both.
    #[test]
    fn it_settles_when_the_hand_holds_still() {
        for (p, held_for, let_go) in [(TOP.pace, 30..80, 12..40), (HILL.pace, 70..130, 50..100)] {
            let (mut more, mut was) = (0.0, 0.0);
            for i in 0..60 {
                more = p.follows(more, 600.0, 1.0 / 60.0, true);
                assert!(p.pull(more) >= was && p.pull(more) - was < 0.2, "{i}: {was} to {}", p.pull(more));
                was = p.pull(more);
            }
            assert!(was > 0.7);
            let formed = more;
            for (held, takes) in [(true, held_for), (false, let_go)] {
                (more, was) = (formed, p.pull(formed));
                let mut n = 0;
                while more > 0.0 {
                    more = p.follows(more, 0.0, 1.0 / 60.0, held);
                    assert!(p.pull(more) <= was && was - p.pull(more) < 0.2, "{n}: {was} to {}", p.pull(more));
                    (was, n) = (p.pull(more), n + 1);
                }
                assert!(takes.contains(&n) && was == 0.0, "calm again after {n} pictures");
            }
        }
        assert!(behind(0.0) == 0.0 && behind(-900.0) == behind(900.0) && behind(1e6) < BEHIND.1);
    }

    /// What Display has to look at: outside of this there is nothing.
    #[test]
    fn it_reaches_no_further_than_it_says() {
        for e in [TOP, HILL, SIDE] {
            for tip in (1..=(e.all() as i32)).step_by(3) {
                for (aside, speed) in [(0.0, 0.0), (e.half, 1800.0), (-e.half, 700.0)] {
                    let b = Belly { tip: tip as f32, off: e.lean(aside), more: behind(speed) };
                    let (from, to) = e.reach(&b);
                    let l = line(&e, &b);
                    assert!(l.iter().enumerate().all(|(i, y)| (from..=to).contains(&(i as f32)) || *y < 0.1), "{tip}: {from} to {to}");
                }
            }
        }
    }

    /// Whatever the finger did, and however long the frames are: no break in its way or in its speed, and never past where it goes.
    #[test]
    fn it_goes_by_itself_without_a_jerk() {
        assert!((0..80).all(|i| (falls(i as f32 * 0.1) - (-(i as f32) * 0.1).exp()).abs() < 1e-6));
        for (from, to, speed, quick) in [(0.0, 918.0, 0.0, 12.0), (322.0, -26.0, 0.0, 16.0), (180.0, 322.0, 2400.0, 15.0), (400.0, 322.0, 900.0, 15.0), (700.0, -26.0, -3000.0, 16.0)] {
            let way = |frame: f32| {
                let (mut g, mut at, mut l) = (Glide::new(from, to, speed, 0.0, quick), from, Vec::new());
                while !g.over(at) {
                    let (was, v) = (at, g.speed);
                    at = g.step(at, frame);
                    assert!((g.speed - v).abs() * frame < 11.0 + 0.6 * speed.abs() * frame, "{from} to {to} at {speed}: from {v} to {} in a frame", g.speed);
                    assert!((at - was - (v + g.speed) * 0.5 * frame).abs() < 3.0);
                    if speed * (to - from) >= 0.0 {
                        assert!((at - to) * (from - to) >= -0.1, "{from} to {to} at {speed}: past it, at {at}");
                    }
                    l.push(at);
                    assert!((l.len() as f32) * frame < 1.6);
                }
                l
            };
            let (a, b) = (way(1.0 / 60.0), way(1.0 / 120.0));
            for (i, at) in a.iter().enumerate() {
                assert!(b.get(2 * i + 1).is_none_or(|b| (at - b).abs() < 0.2), "the same way at any rate");
            }
            let own = Glide::new(from, to, speed, 0.0, quick).speed;
            assert!((own - speed).abs() < 1.0 || speed * (to - from) < 0.0 && own == 650.0, "it goes on at the finger's speed");
        }
    }

    #[test]
    fn it_leans_a_little_and_stays_near_the_middle() {
        assert!((TOP.lean(170.0) - 18.98).abs() < 0.1 && TOP.lean(170.0) == -TOP.lean(-170.0) && TOP.lean(0.0) == 0.0);
        assert!(TOP.lean(1e6) <= TOP.leans.0 && SIDE.lean(1e6) <= SIDE.leans.0);
    }
}
