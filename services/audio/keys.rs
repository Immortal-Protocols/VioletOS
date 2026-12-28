//! The volume's keys: a press is one step, and a key that is held runs on evenly. No hardware in here: process.rs asks it in every pass, and `rustc --edition=2021 --test services/audio/keys.rs` tests it.
//!
//! (The owner, 27 December, of a key that went on in steps, half a second after the press and then every 0.15 s: "it doesn't grow smoothly but in increments, no nice feel to it".) So a key that is held is a hand
//! that pulls: from 0.28 s on, at first half of the scale a second, 0.6 s later all of it a second. From nothing to its loudest it takes a second and a quarter. The line at the phone's top edge goes by the same
//! law (violet's faceplate/slider.rs, "a key"; a test of the edge's holds the two together), so what is heard is the step the line is at, or is on its way to.
//!
//! And from one step to the next the sound itself gets louder softly (`Loud`), or one would hear fifteen of them.

/// The scale's steps (protocol.rs `VOLUME_MAX`).
pub const STEPS: u32 = 15;
/// A key counts once it has been one way for so long; held for so long it runs on; and over so long it gets faster (ms).
const DEBOUNCE_MS: u32 = 20;
pub const HOLDS_MS: u32 = 280;
pub const FASTER_MS: u32 = 600;
/// Each step is set as the line comes near it: with this much of the way to it still to go, in 1000ths of a step.
const NEAR: u32 = 500;

/// How far a key that has been down for `ms` has run by now, in 1000ths of a step.
pub fn ran(ms: u32) -> u32 {
    let t = ms.saturating_sub(HOLDS_MS).min(100_000);
    let f = t.min(FASTER_MS);
    // (half of the scale a second, and from there evenly up to all of it a second)
    STEPS * f * (2 * FASTER_MS + f) / (4 * FASTER_MS) + STEPS * (t - f)
}
/// And how many steps it has set by then, beside the one its press was: one as it begins to run, and then the others.
pub fn steps(ms: u32) -> u32 {
    if ms < HOLDS_MS { 0 } else { 1 + (ran(ms) + NEAR) / 1000 }
}

/// One of the two.
#[derive(Clone, Copy, Default)]
struct Key {
    /// As it was seen last, and since when.
    raw: bool,
    since: u32,
    /// It is down; when it was pressed, and how many steps it has gone on since. (None: it was down before anybody looked, and means nothing.)
    down: bool,
    pressed: Option<(u32, u32)>,
}
impl Key {
    fn at(raw: bool) -> Key {
        Key { raw, down: raw, ..Key::default() }
    }
    /// It is so now: by how many steps it moves the loudness, and whether it was just pressed.
    fn update(&mut self, raw: bool, now: u32, ms: u32) -> (u32, bool) {
        if raw != self.raw {
            (self.raw, self.since) = (raw, now);
        }
        if raw != self.down && now.wrapping_sub(self.since) >= DEBOUNCE_MS * ms {
            self.down = raw;
            self.pressed = raw.then_some((now, 0));
            return (u32::from(raw), raw);
        }
        let Some((from, went)) = &mut self.pressed else { return (0, false) };
        let all = steps(now.wrapping_sub(*from) / ms);
        // (after a minute the counter begins anew: it never goes back)
        let more = all.saturating_sub(*went);
        *went += more;
        (more, false)
    }
    fn held(&self, now: u32, ms: u32) -> Option<u32> {
        self.pressed.map(|(from, _)| now.wrapping_sub(from) / ms)
    }
}

/// Both of them.
#[derive(Clone, Copy, Default)]
pub struct Keys {
    up: Key,
    down: Key,
    /// How often one was pressed, at either end of the scale too (the top edge shows each).
    pub presses: u8,
}
impl Keys {
    /// As they are when Audio starts.
    pub fn at(up: bool, down: bool) -> Keys {
        Keys { up: Key::at(up), down: Key::at(down), presses: 0 }
    }
    /// They are so now (`now` in ticks, `ms` of them a millisecond): by how many steps the loudness changes. Both together change nothing.
    pub fn update(&mut self, up: bool, down: bool, now: u32, ms: u32) -> i32 {
        let (louder, a) = self.up.update(up && !down, now, ms);
        let (quieter, b) = self.down.update(down && !up, now, ms);
        self.presses = self.presses.wrapping_add(u8::from(a) + u8::from(b));
        louder as i32 - quieter as i32
    }
    /// Which of them is down, and for how long by now (ms): 1 louder, -1 quieter.
    pub fn held(&self, now: u32, ms: u32) -> Option<(i32, u32)> {
        self.up.held(now, ms).map(|t| (1, t)).or(self.down.held(now, ms).map(|t| (-1, t)))
    }
}

/// How loud each frame is on its way from one step to another: most of it within a fiftieth of a second (of 32768ths, with ten bits more).
#[derive(Clone, Copy, Default)]
pub struct Loud(i32);
impl Loud {
    const SOFT: u32 = 10;
    /// It is so at once: the output begins.
    pub fn at(gain: i32) -> Loud {
        Loud(gain << Self::SOFT)
    }
    /// The next frame, on the way to `gain`.
    #[inline(always)]
    pub fn next(&mut self, gain: i32) -> i32 {
        let far = (gain << Self::SOFT) - self.0;
        // (the last hair of it at once, or it would never be there)
        self.0 += if far.unsigned_abs() < 1 << Self::SOFT { far } else { far >> Self::SOFT };
        self.0 >> Self::SOFT
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::{vec, vec::Vec};

    const MS: u32 = 19_200;
    /// A phone's keys looked at every 4 ms: (from when, until when) each is down; what the loudness is after each look, from `level` on.
    fn plays(level: i32, up: (u32, u32), down: (u32, u32), until: u32) -> (Vec<(u32, i32)>, Keys) {
        let (mut k, mut l, mut all) = (Keys::at(false, false), level, Vec::new());
        // (the counter goes round while a key is held)
        let start = u32::MAX - 300 * MS;
        for ms in (0..=until).step_by(4) {
            let is = |(a, b): (u32, u32)| ms >= a && ms < b;
            l = (l + k.update(is(up), is(down), start.wrapping_add(ms * MS), MS)).clamp(0, 15);
            all.push((ms, l));
        }
        (all, k)
    }
    const NEVER: (u32, u32) = (1, 0);

    /// A press is one step, however short or long it is, up to a quarter of a second; a contact that bounces is none, and both keys at once change nothing.
    #[test]
    fn a_press_is_one_step() {
        for long in [24, 60, 120, 200, 260] {
            let (all, k) = plays(8, (100, 100 + long), NEVER, 900);
            assert_eq!((all.last().unwrap().1, k.presses, k.held(0, MS)), (9, 1, None), "{long} ms");
            assert!(all.iter().find(|a| a.1 == 9).unwrap().0 <= 124, "at once");
        }
        assert_eq!(plays(8, (100, 116), NEVER, 900).0.last().unwrap().1, 8, "it only bounced");
        assert_eq!(plays(8, NEVER, (100, 220), 900).0.last().unwrap().1, 7);
        let (all, k) = plays(8, (100, 700), (100, 700), 900);
        assert_eq!((all.last().unwrap().1, k.presses), (8, 0));
        // one that was down before anybody looked is none that was pressed
        let mut k = Keys::at(true, false);
        assert!((0..2000).all(|ms| k.update(true, false, ms * MS, MS) == 0) && k.held(0, MS).is_none() && k.presses == 0);
        assert_eq!((2000..2100).map(|ms| k.update(false, false, ms * MS, MS)).sum::<i32>(), 0);
        assert_eq!((2100..2200).map(|ms| k.update(true, false, ms * MS, MS)).sum::<i32>(), 1);
    }

    /// Held it runs on evenly: after 0.28 s a step in no more than 0.12 s, then faster and faster, never one that waits longer than the one before; all fifteen in a second and a quarter. And back in the same way.
    #[test]
    fn held_it_runs_on_evenly() {
        for (from, up, down) in [(0, (0, 3000), NEVER), (15, NEVER, (0, 3000))] {
            let (all, k) = plays(from, up, down, 2900);
            let at: Vec<u32> = all.windows(2).filter(|w| w[0].1 != w[1].1).map(|w| w[1].0).collect();
            assert!(all.windows(2).all(|w| (w[1].1 - w[0].1).abs() <= 1), "one after the other");
            assert_eq!((at.len(), k.presses), (15, 1), "each step once, and it was pressed once");
            assert!(at[0] <= 24 && (300..=308).contains(&at[1]), "the press, and then as it is held: {at:?}");
            // (looked at every 4 ms)
            let between: Vec<u32> = at[1..].windows(2).map(|w| w[1] - w[0]).collect();
            assert!(between.iter().all(|b| (60..=112).contains(b)) && between[1..].windows(2).all(|w| w[1] <= w[0] + 4), "{between:?}");
            assert!((1230..=1300).contains(&(at[14] - at[0])), "all of them: {at:?}");
            assert_eq!(k.held(u32::MAX - 300 * MS, MS).is_some(), true);
        }
    }

    /// It goes half of the scale a second, then faster, then all of it a second; it never goes back, and each step is set a little before it is run.
    #[test]
    fn each_step_is_set_as_the_line_comes_near_it() {
        assert_eq!((ran(280), steps(279), steps(280)), (0, 0, 1));
        assert!((7..=8).contains(&ran(281)) && ran(880) == 6750 && ran(2001) - ran(2000) == 15 && ran(u32::MAX) > 15_000);
        for ms in 281..4000 {
            assert!(ran(ms) >= ran(ms - 1) && (NEAR..=1000 + NEAR).contains(&(1000 * steps(ms) - ran(ms))), "{ms}: {} {}", ran(ms), steps(ms));
        }
    }

    /// A step of the loudness is no jump in what one hears: each frame is as loud as the one before by next to nothing, it is there within a tenth of a second, and exactly.
    #[test]
    fn it_gets_louder_softly() {
        for (from, to) in [(0, 654), (4629, 6173), (27571, 32767), (32767, 27571), (924, 0)] {
            let mut l = Loud::at(from);
            assert_eq!(l.next(from), from);
            let mut was = from;
            let mut all = vec![];
            for _ in 0..4800 * 3 {
                let now = l.next(to);
                assert!((now - was).abs() <= (to - from).abs() / 1024 + 1 && (to - now) * (to - from).signum() >= 0);
                was = now;
                all.push(now);
            }
            assert!((all[4800] - to).abs() <= 1 + (to - from).abs() / 90 && was == to, "{from} to {to}: {was}");
        }
    }
}
