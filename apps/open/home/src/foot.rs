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
    spring::{self, Motion},
    tokens::{self, duration},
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

/// The same curve cut off at `cut` seconds.
pub fn expo_over(t: f32, cut: f32) -> f32 {
    expo_tau(t, cut, resize::TAU)
}

/// x(t) = 1 − e^(−t / tau), cut off at `cut` and stretched to end at 1 there.
fn expo_tau(t: f32, cut: f32, tau: f32) -> f32 {
    if t <= 0.0 {
        0.0
    } else if t >= cut {
        1.0
    } else {
        (1.0 - (-t / tau).exp()) / (1.0 - (-cut / tau).exp())
    }
}

/// The lid's own curve (os.css `.os-bin-lid`: a `linear()` list of seventeen points, 0.2979
/// at the first sixteenth): the exponential with tau 0.177 of its duration, so it ends at rest
/// however long it takes (0.18 s opening, 0.3 s shutting). Edit mode's fixed tau of 0.085 s
/// left the 34° lid still turning at about 54°/s where the 0.18 s cut stopped it.
pub fn lid(t: f32, dur: f32) -> f32 {
    expo_tau(t, dur, LID_TAU * dur)
}

/// The lid's tau, as a part of its duration.
const LID_TAU: f32 = 0.177;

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
pub enum Curve {
    /// the design's standard curve, cubic-bezier(0.2, 0, 0, 1) (the bin coming and going, a
    /// colour, a carried tile's scale)
    Standard,
    /// the lid's exponential, which ends at rest (`lid`)
    Lid,
}

/// A value on its way: from `from` to `to`, `delay` seconds after `at`, over `dur` seconds.
#[derive(Clone, Copy)]
pub struct Tween {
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
    pub fn value(&self, now: Instant) -> f32 {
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
            Curve::Lid => lid(t, self.dur),
        };
        self.from + (self.to - self.from) * k
    }
    pub fn at(v: f32) -> Self {
        Tween { from: v, to: v, ..Default::default() }
    }
    pub fn target(&self) -> f32 {
        self.to
    }
    pub fn aim(&mut self, to: f32, now: Instant, delay: f32, dur: f32, curve: Curve) {
        self.from = self.value(now);
        self.to = to;
        self.at = Some(now);
        self.delay = delay;
        self.dur = dur;
        self.curve = curve;
    }
    pub fn set(&mut self, v: f32) {
        *self = Tween { from: v, to: v, ..Default::default() };
    }
    pub fn moving(&self, now: Instant) -> bool {
        self.at.is_some_and(|at| now.saturating_duration_since(at).as_secs_f32() < self.delay + self.dur)
    }
}

/// The key at the foot: whether the carried tile is over it, and its movements.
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
    /// where the key stands: 0 in its place, 1 below the glass by its height and 32 (os.css
    /// `.os-done`: it comes up when edit mode begins and goes down when it ends, on the snap
    /// spring, 0.24 s and 0.8)
    rise: Motion,
    /// its tone: 0 Done's (strong), 1 Delete's (fault), on the standard curve over `quick`
    /// (os.css: `background-color` on `duration-quick`, `ease-standard`); the word itself
    /// changes at once, as the reference's text does
    tone: Tween,
}

impl Default for Foot {
    fn default() -> Self {
        Foot { over: false, bin: Tween::default(), lid: Tween::default(), grow: Tween::default(), dropped: None, rise: Motion::at(1.0), tone: Tween::default() }
    }
}

/// How near its place the key's spring rests (a part of its way).
const RISE_REST: f32 = 0.001;

impl Foot {
    /// Everything but where the key stands and its tone, as at rest.
    fn rested(&mut self) {
        let (rise, tone) = (self.rise, self.tone);
        *self = Foot { rise, tone, ..Foot::default() };
    }

    /// A tile is picked up: the key starts as it is at rest.
    pub fn carry(&mut self) {
        self.rested();
    }

    /// Edit mode is on (the key comes up) or off (it goes down), from where it is.
    pub fn show(&mut self, on: bool) {
        let to = if on { 0.0 } else { 1.0 };
        if self.rise.target != to {
            self.rise.aim(to);
        }
    }

    /// The key in its place, or gone, at once (Home shown anew).
    pub fn place(&mut self, on: bool) {
        self.rise.set(if on { 0.0 } else { 1.0 });
    }

    /// One frame: the key's spring to `now`, and its tone toward Delete's or Done's.
    pub fn step(&mut self, deleting: bool, now: Instant) {
        self.rise.advance(now, &tokens::spring::SNAP, RISE_REST);
        let to = if deleting { 1.0 } else { 0.0 };
        if self.tone.target() != to {
            self.tone.aim(to, now, 0.0, duration::QUICK / 1000.0, Curve::Standard);
        }
    }

    /// Where the key stands: 0 in its place, 1 gone below the glass.
    pub fn rise(&self) -> f32 {
        self.rise.value
    }

    /// Its tone: 0 Done's, 1 Delete's.
    pub fn tone(&self, now: Instant) -> f32 {
        self.tone.value(now)
    }

    /// The key is coming up or going down.
    pub fn key_moving(&self) -> bool {
        self.rise.moving()
    }

    /// Any of the key is on the glass (or on its way).
    pub fn shown(&self) -> bool {
        self.rise.moving() || self.rise.value < 1.0 - RISE_REST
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
        self.lid.aim(to, now, 0.0, lid, Curve::Lid);
        self.grow.aim(to, now, 0.0, duration::QUICK / 1000.0, Curve::Standard);
    }

    /// Let go over the key: the lid begins to shut `shutAfter` later and is shut `lidShuts`
    /// after that, on the exponential curve.
    pub fn drop(&mut self, now: Instant) {
        self.dropped = Some(now);
        self.lid.aim(0.0, now, edit_foot::bin::SHUT_AFTER, edit_foot::bin::LID_SHUTS, Curve::Lid);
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

    /// Edit mode has ended, or Home is shown anew: the key's bin and lid at rest at once (where
    /// the key stands and its tone go on: `show`, `place`).
    pub fn reset(&mut self) {
        self.rested();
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
    #[allow(dead_code)]
    pub fn moving(&self, now: Instant) -> bool {
        self.bin.moving(now) || self.lid.moving(now) || self.grow.moving(now) || self.tone.moving(now) || self.rise.moving()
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

    /// The lid's turns end at rest, opening in 0.18 s as shutting in 0.3 s, and follow the
    /// reference's list (0.2979 at the first sixteenth) (home-23).
    #[test]
    fn the_lid_ends_its_turn_at_rest() {
        let _look = violet::faceplate::look::hold_worn();
        for dur in [edit_foot::bin::APPEARS, edit_foot::bin::LID_SHUTS] {
            assert!((lid(dur / 16.0, dur) - 0.2979).abs() < 0.003, "{}", lid(dur / 16.0, dur));
            // its speed in the last hundredth of its time, in degrees a second
            let h = dur / 100.0;
            let speed = (lid(dur, dur) - lid(dur - h, dur)) / h * edit_foot::bin::LID_OPEN.abs();
            assert!(speed < 6.0, "{dur}: {speed} °/s at the end");
            assert_eq!(lid(dur, dur), 1.0);
        }
        // edit mode's own curve, cut at 0.18 s, ended turning fast
        let h = 0.0018;
        let old = (expo_over(0.18, 0.18) - expo_over(0.18 - h, 0.18)) / h * 34.0;
        assert!(old > 40.0, "{old}");
    }

    /// Done comes up from under the glass on the snap spring when edit mode begins and goes
    /// down when it ends; its tone goes to Delete's on the standard curve (home-16).
    #[test]
    fn the_key_comes_up_and_goes_down_on_the_snap_spring() {
        let _look = violet::faceplate::look::hold_worn();
        let mut f = Foot::default();
        assert!(!f.shown() && f.rise() == 1.0);
        f.show(true);
        assert!(f.key_moving());
        // stepped as frames: it reaches its place within about the spring's response, with
        // the small swing of a damping of 0.8, and rests
        let mut m = f.rise;
        let mut least = 1.0f32;
        let mut at = None;
        for k in 1..120 {
            m.step(1.0 / 60.0, &tokens::spring::SNAP, RISE_REST);
            least = least.min(m.value);
            if at.is_none() && m.value < 0.05 {
                at = Some(k);
            }
        }
        assert!(at.is_some_and(|k| k <= 16), "{at:?}");
        assert!(least < 0.0 && least > -0.05, "a small swing past its place: {least}");
        assert!(!m.moving() && m.value == 0.0);
        // a second `show` with the same aim does not start it again
        f.place(true);
        f.show(true);
        assert!(!f.key_moving() && f.shown());
        f.show(false);
        assert!(f.key_moving());
        // carrying and resting leave it where it is
        f.place(true);
        f.carry();
        f.reset();
        assert_eq!(f.rise(), 0.0);
        // the tone
        let t0 = Instant::now();
        f.step(true, t0);
        assert_eq!(f.tone(t0), 0.0);
        let q = duration::QUICK / 1000.0;
        let half = f.tone(t0 + Duration::from_secs_f32(q / 2.0));
        assert!(half > 0.5 && half < 1.0, "ease-standard is past half at half time: {half}");
        assert_eq!(f.tone(t0 + Duration::from_secs_f32(q)), 1.0);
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
