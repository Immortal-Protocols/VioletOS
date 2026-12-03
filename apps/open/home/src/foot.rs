//! The key at the foot of edit mode (Round 24, os/shell.js › carry, os.css › .os-done and
//! .os-bin; interactions.editFoot): "Done"; "Delete" while a tile is carried; with the tile
//! over it the key grows and a bin of nine by nine dots comes in beside the word, its lid open;
//! let go there and the lid shuts on the tile.
//!
//! What moves here moves by time, not by the finger: each part is a value on its way from
//! where it was to where it is going, read at the moment of drawing.
use std::time::Instant;
use violet::faceplate::{
    interactions::{edit_foot, resize},
    spring,
    tokens::duration,
};

/// The bin: (column, row, on the lid) of every dot, nine by nine at the pitch of the bin
/// (os/shell.js `BIN`): the lid, a row of nine and a handle of three over its middle; the
/// body, a rim of seven, two sides, two slats and a base of five.
pub const BIN: [(f32, f32, bool); 42] = {
    let mut out = [(0.0, 0.0, false); 42];
    let mut n = 0;
    let mut c = 0;
    while c < 9 {
        out[n] = (c as f32, 1.0, true);
        n += 1;
        c += 1;
    }
    let mut c = 3;
    while c <= 5 {
        out[n] = (c as f32, 0.0, true);
        n += 1;
        c += 1;
    }
    let mut c = 1;
    while c <= 7 {
        out[n] = (c as f32, 3.0, false);
        n += 1;
        c += 1;
    }
    let mut r = 4;
    while r <= 8 {
        out[n] = (1.0, r as f32, false);
        out[n + 1] = (7.0, r as f32, false);
        n += 2;
        r += 1;
    }
    let mut r = 4;
    while r <= 7 {
        out[n] = (3.0, r as f32, false);
        out[n + 1] = (5.0, r as f32, false);
        n += 2;
        r += 1;
    }
    let mut c = 2;
    while c <= 6 {
        out[n] = (c as f32, 8.0, false);
        n += 1;
        c += 1;
    }
    out
};

/// The one curve of edit mode (interactions.resize): x(t) = 1 − e^(−t / tau), cut off at
/// `duration` and stretched so that it ends at 1 there (os/shell.js `EXPO`). `t` in seconds.
pub fn expo(t: f32) -> f32 {
    expo_over(t, resize::DURATION)
}

/// The same curve cut off at `cut` seconds (the lid shuts on it in 0.3 s).
pub fn expo_over(t: f32, cut: f32) -> f32 {
    if t <= 0.0 {
        0.0
    } else if t >= cut {
        1.0
    } else {
        (1.0 - (-t / resize::TAU).exp()) / (1.0 - (-cut / resize::TAU).exp())
    }
}

/// How a tile goes into the bin: the reference's `cubic-bezier(0.4, 0, 1, 1)` (os/shell.js,
/// the tile's last animation), slow at first and gone at full speed.
pub fn swallow(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let bez = |s: f32, a: f32, b: f32| 3.0 * (1.0 - s) * (1.0 - s) * s * a + 3.0 * (1.0 - s) * s * s * b + s * s * s;
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if bez(mid, 0.4, 1.0) < t { lo = mid } else { hi = mid }
    }
    bez((lo + hi) / 2.0, 0.0, 1.0)
}

#[derive(Clone, Copy, PartialEq)]
enum Curve {
    /// the design's standard curve, cubic-bezier(0.2, 0, 0, 1) (the bin coming and going)
    Standard,
    /// the exponential curve of edit mode (the lid shutting)
    Expo,
}

/// A value on its way: from `from` to `to`, `delay` seconds after `at`, over `dur` seconds.
#[derive(Clone, Copy)]
struct Tween {
    from: f32,
    to: f32,
    at: Option<Instant>,
    delay: f32,
    dur: f32,
    curve: Curve,
}

impl Default for Tween {
    fn default() -> Self {
        Self { from: 0.0, to: 0.0, at: None, delay: 0.0, dur: 0.0, curve: Curve::Standard }
    }
}

impl Tween {
    fn value(&self, now: Instant) -> f32 {
        let Some(at) = self.at else { return self.to };
        let t = now.saturating_duration_since(at).as_secs_f32() - self.delay;
        if t <= 0.0 {
            return self.from;
        }
        if t >= self.dur {
            return self.to;
        }
        let k = match self.curve {
            Curve::Standard => spring::ease(t / self.dur),
            Curve::Expo => expo_over(t, self.dur),
        };
        self.from + (self.to - self.from) * k
    }
    fn aim(&mut self, to: f32, now: Instant, delay: f32, dur: f32, curve: Curve) {
        self.from = self.value(now);
        self.to = to;
        self.at = Some(now);
        self.delay = delay;
        self.dur = dur;
        self.curve = curve;
    }
    fn set(&mut self, v: f32) {
        *self = Tween { from: v, to: v, ..Default::default() };
    }
    fn moving(&self, now: Instant) -> bool {
        self.at.is_some_and(|at| now.saturating_duration_since(at).as_secs_f32() < self.delay + self.dur)
    }
}

/// The key at the foot: whether the carried tile is over it, and its three movements.
#[derive(Default)]
pub struct Foot {
    over: bool,
    /// the bin: 0 not there, 1 there (its room beside the word, and its dots)
    bin: Tween,
    /// the lid: 0 shut, 1 open (turned `lidOpen` degrees)
    lid: Tween,
    /// the key: 0 its size, 1 grown by `over`
    grow: Tween,
    /// when a tile was let go into the bin
    dropped: Option<Instant>,
}

impl Foot {
    /// A tile is picked up: the key starts as it is at rest.
    pub fn carry(&mut self) {
        *self = Foot::default();
    }

    /// The carried tile is over the key, or not (only a tile that can be taken off Home).
    pub fn hover(&mut self, over: bool, now: Instant) {
        if over == self.over || self.dropped.is_some() {
            return;
        }
        self.over = over;
        let to = if over { 1.0 } else { 0.0 };
        self.bin.aim(to, now, 0.0, edit_foot::bin::APPEARS, Curve::Standard);
        // (os.css: the lid turns on the exponential curve, open in `appears`, shut in `lidShuts`)
        let lid = if over { edit_foot::bin::APPEARS } else { edit_foot::bin::LID_SHUTS };
        self.lid.aim(to, now, 0.0, lid, Curve::Expo);
        self.grow.aim(to, now, 0.0, duration::QUICK / 1000.0, Curve::Standard);
    }

    /// Let go over the key: the lid begins to shut `shutAfter` later and is shut `lidShuts`
    /// after that, on the exponential curve.
    pub fn drop(&mut self, now: Instant) {
        self.dropped = Some(now);
        self.lid.aim(0.0, now, edit_foot::bin::SHUT_AFTER, edit_foot::bin::LID_SHUTS, Curve::Expo);
    }

    /// `stays` after the drop the key is "Done" again: the bin goes, the key comes back to
    /// its size.
    pub fn rest(&mut self, now: Instant) {
        if self.dropped.take().is_none() && !self.over {
            return;
        }
        self.over = false;
        self.bin.aim(0.0, now, 0.0, edit_foot::bin::APPEARS, Curve::Standard);
        self.grow.aim(0.0, now, 0.0, duration::QUICK / 1000.0, Curve::Standard);
        self.lid.set(0.0);
    }

    /// Edit mode has ended, or Home is shown anew: the key at rest at once.
    pub fn reset(&mut self) {
        *self = Foot::default();
    }

    pub fn dropped(&self) -> bool {
        self.dropped.is_some()
    }

    /// Seconds since the tile was let go into the bin.
    pub fn since_drop(&self, now: Instant) -> Option<f32> {
        self.dropped.map(|at| now.saturating_duration_since(at).as_secs_f32())
    }

    pub fn bin(&self, now: Instant) -> f32 {
        self.bin.value(now)
    }
    pub fn lid(&self, now: Instant) -> f32 {
        self.lid.value(now)
    }
    pub fn grown(&self, now: Instant) -> f32 {
        self.grow.value(now)
    }

    /// Is anything of the key still moving.
    pub fn moving(&self, now: Instant) -> bool {
        self.bin.moving(now) || self.lid.moving(now) || self.grow.moving(now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn the_bin_has_a_lid_of_twelve_dots_and_a_body_of_thirty() {
        let _look = violet::faceplate::look::hold_worn();
        assert_eq!(BIN.iter().filter(|d| d.2).count(), 12);
        assert_eq!(BIN.iter().filter(|d| !d.2).count(), 30);
        assert!(BIN.iter().all(|&(c, r, _)| c < edit_foot::bin::COLS && r < edit_foot::bin::ROWS));
    }

    #[test]
    fn the_curve_is_63_percent_of_the_way_after_one_tau_and_ends_at_one() {
        let _look = violet::faceplate::look::hold_worn();
        assert!((expo(resize::TAU) - 0.632).abs() < 0.01, "{}", expo(resize::TAU));
        assert!(expo(3.0 * resize::TAU) > 0.94);
        assert_eq!(expo(resize::DURATION), 1.0);
        let mut last = 0.0;
        for i in 0..=60 {
            let v = expo(i as f32 * 0.01);
            assert!(v >= last && v <= 1.0, "it never passes its place");
            last = v;
        }
    }

    #[test]
    fn over_the_key_the_lid_opens_and_let_go_it_shuts_in_three_tenths_after_a_tenth() {
        let _look = violet::faceplate::look::hold_worn();
        let t0 = Instant::now();
        let at = |s: f32| t0 + Duration::from_secs_f32(s);
        let mut f = Foot::default();
        f.carry();
        f.hover(true, t0);
        assert!(f.moving(at(0.1)));
        assert_eq!(f.bin(at(edit_foot::bin::APPEARS)), 1.0);
        assert_eq!(f.lid(at(edit_foot::bin::APPEARS)), 1.0);
        let drop = at(0.5);
        f.drop(drop);
        assert_eq!(f.lid(at(0.5 + edit_foot::bin::SHUT_AFTER * 0.9)), 1.0, "the lid waits");
        assert!(f.lid(at(0.5 + edit_foot::bin::SHUT_AFTER + 0.05)) < 1.0);
        assert_eq!(f.lid(at(0.5 + edit_foot::bin::SHUT_AFTER + edit_foot::bin::LID_SHUTS)), 0.0);
        assert_eq!(f.bin(at(0.9)), 1.0, "the bin stays while the lid shuts");
        f.rest(at(0.5 + edit_foot::bin::STAYS));
        assert_eq!(f.bin(at(0.5 + edit_foot::bin::STAYS + edit_foot::bin::APPEARS)), 0.0);
    }
}
