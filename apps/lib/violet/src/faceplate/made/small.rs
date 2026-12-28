//! The small one of what is made of her dots, as a sign among others (an app is her ring as it is: closes.rs): her ring is the outline itself. What of it is closed is a line, which begins in the middle of its top and grows clockwise; the rest is her dust, which
//! goes on round it, with the light in it.
use super::*;

/// How many places there are on it. Where they are dust still, so many of them are seen: fewer in the smallest, and each thicker.
const N: usize = 150;
const FEW: (f32, f32) = (0.42, 0.75);
/// The circle goes over into the outline on this.
pub(super) const GOES_OVER: Spring = spring(0.75, 1.);
/// How much of a circle of its box her ring is; so high is the outline beside it (a square is seen as larger than a circle as wide, and a phone as smaller).
const ROUND: f32 = 0.72;
fn beside_it(what: What) -> f32 {
    match what {
        What::App => 0.90,
        What::Phone => 1.16,
        What::Copy => 1.,
    }
}
pub(super) fn high(what: What, side: f32) -> f32 {
    side * ROUND * beside_it(what)
}
/// The line is a little paler than ink until the last light has run along it.
const LINE: f32 = 0.84;

/// How it is to be seen.
struct Closing {
    what: What,
    seen: f32,
    share: f32,
    /// How much of the circle has gone over into the outline; how far it fell apart; how much of it waits, and how much there is of the light at its top.
    over: f32,
    fell: f32,
    waits: f32,
    top: f32,
    /// Where its light is (rounds), and how strong; how far the dust is in its stirring; how far the last light has come (rounds).
    light: f32,
    lamp: f32,
    stirs: f32,
    last: f32,
}

/// The small one for whoever keeps no `Made` of it, but only how far it is seen to be (`Growing`) and a clock (s).
#[allow(clippy::too_many_arguments)]
pub fn small(cv: &mut Canvas, (cx, cy): (f32, f32), side: f32, what: What, share: f32, now: f64, ink: Color) {
    let now = if moving() { now } else { 0. };
    let (light, stirs) = ((now / f64::from(LIGHT)).fract() as f32, (now * 1.3).rem_euclid(f64::from(TAU)) as f32);
    let share = share.clamp(0., 1.);
    if what == What::App && !flower() && !dots() {
        return ring::draw_closing(cv, (cx, cy), side * closes::AS_A_SIGN, share, now, ink);
    }
    if what == What::App && flower() {
        return plant::stands_so_far(cv, (cx, cy), side, share, now, ink);
    }
    closing(cv, (cx * SCALE, cy * SCALE), side, ink, &Closing { what, seen: 1., share, over: 1., fell: 0., waits: 0., top: 0., light, lamp: 1., stirs, last: if share >= 1. { NEVER } else { -1. } });
}

impl Dust {
    pub(super) fn draw_small(&self, cv: &mut Canvas, mid: (f32, f32), side: f32, ink: Color, seen: f32) {
        let (now, lives, waits) = (self.t + self.rest, self.lives + self.rest * self.pace, self.waits());
        let fell = if self.stands == Stands::Failed { round(((now - self.since) / FALLS).min(1.)) } else { 0. };
        let last = if self.lapped { (self.whole + self.rest) / LAP * 1.1 } else { -1. };
        closing(cv, mid, side, ink, &Closing { what: self.what, seen, share: self.far(), over: self.over.value, fell, waits, top: waits * waiting(now), light: lives / LIGHT, lamp: self.pace.min(1.) * (1. - waits), stirs: lives * 1.3, last });
    }
}

fn closing(cv: &mut Canvas, mid: (f32, f32), side: f32, ink: Color, c: &Closing) {
    let large = smooth(20., 46., side);
    let (circle, line) = (side * ROUND / 2., if c.what == What::App { Outline::Sign } else { c.what.outline() });
    let high = high(c.what, side);
    let wide = mix(1.7, 2.6, large);
    let few = mix(FEW.0, FEW.1, large);
    // (its ends are round, so it begins and ends by so much later and earlier; only a whole one is closed)
    let end = wide / 2. / (high * line.long()) * smooth(1., 0.97, c.share);
    sheet(cv, mid, (side / 2. + 4.) * SCALE, ink, c.seen, |cover, w, corner| {
        let mid = (mid.0 - corner.0 as f32, mid.1 - corner.1 as f32);
        for i in 0..N {
            let at = (i as f32 + 0.8 * (own(i, 61) - 0.5)) / N as f32;
            let full = smooth(-0.004, 0.004, c.share - end - at) * smooth(-0.004, 0.004, at - end + if end > 0. { 0. } else { 1. });
            // (the golden cut: any part of them lies as evenly as all)
            let there = full + (1. - full) * f32::from(u8::from((i as f32 * 0.618_034).fract() < few));
            if there < 0.01 {
                continue;
            }
            let near = |to: f32, behind: f32, ends: f32| (behind / 0.02).min(1.) * smooth(to, 0., behind) * ends;
            let lit = near(0.32, (c.light - at).rem_euclid(1.), c.lamp);
            let last = if c.last > at { near(0.3, c.last - at, 1.) } else { 0. };
            let top = c.top * smooth(0.15, 0., 0.5 - (at - 0.5).abs());
            // where it is: on the circle, or as far round the outline, and as dust a little beside that
            let beside = ((own(i, 62) + own(i, 63) + own(i, 64) - 1.5) * mix(0.10, 0.13, large) + 0.02 * (c.stirs + own(i, 65) * TAU).sin()) * circle * (1. - full) * (1. - 0.4 * c.waits);
            let (s, co) = (at * TAU).sin_cos();
            let p = line.at(at);
            let (mut x, mut y) = (mix(s * circle, p.x * high, c.over), mix(-co * circle, p.y * high, c.over));
            let (nx, ny) = (mix(s, p.nx, c.over), mix(-co, p.ny, c.over));
            let (fx, fy) = ring::fallen(i, side);
            (x, y) = (x + nx * beside + fx * c.fell, y + ny * beside + fy * c.fell);
            let dust = (0.75 + 0.95 * own(i, 66).powi(2)) * mix(1., 1.25, large) * (1. + 0.3 * lit + 0.3 * top);
            let passed = smooth(0., 0.1, c.last - at);
            let inked = mix(LINE, 1., passed.max(last)) * mix(1., 0.55, c.waits) + 0.45 * top;
            let dusty = mix(0.42 + 0.5 * lit, 0.20, c.waits) + 0.7 * top;
            let m = Mark { at: (x, y), size: mix(dust, wide * mix(1., 0.72, c.fell), full) * (1. + 0.34 * last), light: mix(dusty, inked, full).min(1.) * there, tail: None };
            m.covers(mid, |x, y, c| lay(cover, w, x, y, c, full));
        }
    });
}
