//! The time Radio has from the iPhone of Phone Internet, and which times it takes.
//!
//! The iPhone's answer comes over the encrypted link (ip/relay_link.c), so it is from
//! the paired iPhone. That iPhone's own clock can still be wrong, and a clock set back
//! would make old certificates valid again. So no time from before `floor` is taken.

/// January 1, 2024: older than any VioletOS that has this.
pub const OLDEST: u32 = 1_704_067_200;

pub struct PhoneClock {
    /// It is at least this late: the wall clock of the Open Runtime, which starts at the
    /// image's build and which NTP corrects. Never set from what an iPhone said, or one
    /// wrong answer from the future would refuse every right one after it.
    floor: u32,
    /// (seconds, tick at those seconds). The 32-bit tick counter wraps every few minutes,
    /// so `tick` moves this on every pass of Radio's loop.
    now: Option<(u32, u32)>,
}

impl PhoneClock {
    pub const fn new() -> Self {
        Self { floor: OLDEST, now: None }
    }
    /// VioletOS knows that it is at least `secs`. An earlier time (0: unknown) changes nothing.
    pub fn at_least(&mut self, secs: u64) {
        self.floor = self.floor.max(u32::try_from(secs).unwrap_or(0));
    }
    /// The iPhone says it is `secs`. A time from before the floor is refused and leaves the clock as it was.
    pub fn offer(&mut self, secs: u32, tick: u32) -> bool {
        let taken = secs >= self.floor;
        if taken {
            self.now = Some((secs, tick));
        }
        taken
    }
    pub fn tick(&mut self, tick: u32, per_s: u32) {
        if let Some((secs, at)) = self.now {
            let whole = tick.wrapping_sub(at) / per_s;
            self.now = Some((secs.saturating_add(whole), at.wrapping_add(whole * per_s)));
        }
    }
    /// Unix time, or 0 without one.
    pub fn unix(&self) -> u32 {
        self.now.map_or(0, |(secs, _)| secs)
    }
}
