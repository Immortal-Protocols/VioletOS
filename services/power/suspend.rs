//! Suspend to RAM on the handset: Power's decisions around a sleep the board
//! makes (targets/moto-g-pure/suspend.rs makes it, through the supervisor and
//! the kernel's power operations, platform/sel4/board/wifi/power.h). Touches
//! no hardware; tested on the host (tests/integration/scenarios/suspend.rs).
//!
//! - What woke the SoC: the SPM's wake bits, as policy's WAKE_* bits.
//! - A run of sleeps for the cable (`power suspend S N`): N sleeps of S
//!   seconds, AWAKE_MS apart, each recorded.
//! - The order around one sleep: the board's parts are gated in order before
//!   it and given back in reverse after it; a part that would not gate is left
//!   as it was and not restored, and a refused sleep restores at once.

/// policy.rs's WAKE_* bits (process.rs checks they are the same); this file
/// is built alone for the host tests.
pub const WAKE_KEY: u32 = 1;
pub const WAKE_TIMER: u32 = 4;
pub const WAKE_NETWORK: u32 = 8;

/// The SPM's wake bits (SPM_SW_RSV_0 after a sleep; the factory kernel's
/// wakesrc names).
pub const R12_PCM_TIMER: u32 = 1 << 0;
pub const R12_KP_IRQ: u32 = 1 << 2;
pub const R12_CONN2AP: u32 = 1 << 5;
pub const R12_EINT: u32 = 1 << 6;
pub const R12_CONN_WDT: u32 = 1 << 7;
pub const R12_PCM_WDT: u32 = 1 << 13;
pub const R12_USB_CDSC: u32 = 1 << 14;
pub const R12_USB_POWERDWN: u32 = 1 << 15;
pub const R12_SYS_TIMER: u32 = 1 << 16;
pub const R12_EINT_SECURE: u32 = 1 << 17;
pub const R12_CPU_IRQ: u32 = 1 << 29;

/// policy WAKE_* bits for the SPM's wake bits. The PMIC's interrupt (the
/// power key) comes in as an external interrupt (EINT) and the keypad as
/// KP; the connectivity chip as CONN2AP or its watchdog. Anything else (the
/// cable, a timer of the SoC's) only needs the CPU for a while, as a timer.
pub fn wake_bits(r12: u32) -> u32 {
    let mut w = 0;
    if r12 & (R12_EINT | R12_EINT_SECURE | R12_KP_IRQ) != 0 {
        w |= WAKE_KEY;
    }
    if r12 & (R12_CONN2AP | R12_CONN_WDT) != 0 {
        w |= WAKE_NETWORK;
    }
    if w == 0 && r12 != 0 {
        w = WAKE_TIMER;
    }
    w
}

/// How long the cable's run stays awake between two sleeps: enough for the
/// Mac to see USB Diagnostics come back and ask it something.
pub const AWAKE_MS: u64 = 8_000;
/// The first sleep of a run waits this long, so the reply that started it
/// leaves over USB first.
pub const START_MS: u64 = 2_000;

/// One sleep, as the board reports it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    /// What the monitor said: 0 when it slept and came back.
    pub refused: u32,
    /// The counter's advance across the call, in milliseconds.
    pub slept_ms: u32,
    /// The SPM's wake bits and raw wake status.
    pub r12: u32,
    pub raw: u32,
    /// The PMIC's power key interrupt status after the sleep (bit 0 set: the
    /// key was pressed while asleep).
    pub key: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Record {
    pub seconds: u32,
    pub outcome: Outcome,
    /// Milliseconds since boot when it ended.
    pub at: u32,
    /// The parts that were gated (bit i: part i).
    pub gated: u32,
}

pub const RECORDS: usize = 32;

/// The last RECORDS sleeps and the totals since boot.
pub struct Log {
    records: [Record; RECORDS],
    pub count: u32,
    pub failures: u32,
    pub asleep_ms: u64,
    pub woke_by: [u32; 4], // timer, key, network, other
}

impl Log {
    pub const fn new() -> Self {
        Self { records: [Record { seconds: 0, outcome: Outcome { refused: 0, slept_ms: 0, r12: 0, raw: 0, key: 0 }, at: 0, gated: 0 }; RECORDS], count: 0, failures: 0, asleep_ms: 0, woke_by: [0; 4] }
    }
    pub fn push(&mut self, r: Record) {
        self.records[self.count as usize % RECORDS] = r;
        self.count = self.count.wrapping_add(1);
        if r.outcome.refused != 0 {
            self.failures += 1;
            return;
        }
        self.asleep_ms += u64::from(r.outcome.slept_ms);
        let w = wake_bits(r.outcome.r12) | if r.outcome.key & 1 != 0 { WAKE_KEY } else { 0 };
        let slot = if w & WAKE_KEY != 0 { 1 } else if w & WAKE_NETWORK != 0 { 2 } else if r.outcome.r12 & R12_PCM_TIMER != 0 { 0 } else { 3 };
        self.woke_by[slot] += 1;
    }
    /// The nth most recent sleep (0 the last).
    pub fn recent(&self, n: usize) -> Option<Record> {
        if n >= RECORDS || n as u32 >= self.count {
            return None;
        }
        Some(self.records[(self.count as usize - 1 - n) % RECORDS])
    }
}

/// The cable's run of sleeps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Run {
    pub seconds: u32,
    pub left: u32,
    pub next_at: u64,
}

impl Run {
    pub const fn idle() -> Self {
        Self { seconds: 0, left: 0, next_at: 0 }
    }
    /// `power suspend S N`: false for a length or count out of range. N = 0
    /// stops a run.
    pub fn start(&mut self, seconds: u32, count: u32, now: u64) -> bool {
        if count == 0 {
            *self = Self::idle();
            return true;
        }
        if seconds == 0 || seconds > MAX_SECONDS || count > 255 {
            return false;
        }
        *self = Self { seconds, left: count, next_at: now + START_MS };
        true
    }
    /// The length of the sleep due now, if one is.
    pub fn due(&self, now: u64) -> Option<u32> {
        (self.left > 0 && now >= self.next_at).then_some(self.seconds)
    }
    /// A sleep of the run ended at `now`.
    pub fn done(&mut self, now: u64) {
        self.left = self.left.saturating_sub(1);
        self.next_at = now + AWAKE_MS;
    }
    /// Milliseconds until Power must run for the run, if it is going.
    pub fn next_ms(&self, now: u64) -> Option<u64> {
        (self.left > 0).then(|| self.next_at.saturating_sub(now).max(1))
    }
}

/// The longest sleep a request may ask for (power.h ELLIS_SLEEP_MAX_S).
pub const MAX_SECONDS: u32 = 3600;
/// Asleep with the screen off and nothing else due, the system still wakes
/// this often for the battery and the temperature.
pub const HOUSEKEEPING_S: u32 = 300;

/// The length of an automatic sleep: until the alarm (rounded up to a
/// second, at least one), never longer than the housekeeping period.
pub fn sleep_seconds(now: u64, alarm: Option<u64>) -> u32 {
    match alarm {
        Some(at) => (at.saturating_sub(now).div_ceil(1000) as u32).clamp(1, HOUSEKEEPING_S),
        None => HOUSEKEEPING_S,
    }
}

/// Automatic sleeps (`power suspend auto on|off|force`): off by default.
/// On, the handset sleeps whenever policy.rs has decided to suspend (the
/// screen is off and no wake lock is held) and no cable is in: on USB the
/// phone stays awake, so the Mac's tools keep reaching USB Diagnostics.
/// Force sleeps on the cable too (a test: USB goes and comes back with each
/// sleep). After a wake that is not the user's the system stays up
/// LINGER_MS, then sleeps again; the user's key turns the screen on (the
/// Open Runtime counts the press), which ends policy's suspend.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Off,
    On,
    Force,
}

pub const LINGER_MS: u64 = 5_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Auto {
    pub mode: Mode,
    linger_until: u64,
}

impl Auto {
    pub const fn new() -> Self {
        Self { mode: Mode::Off, linger_until: 0 }
    }
    pub fn set(&mut self, mode: Mode, now: u64) {
        self.mode = mode;
        // A change of mode waits like a wake, so its reply leaves first.
        self.linger_until = now + LINGER_MS;
    }
    /// The length of the sleep to make now, if one is due: `suspend` is
    /// policy's decision (Snapshot::suspended), `cable` whether VBUS is in.
    pub fn due(&self, now: u64, suspend: bool, cable: bool, alarm: Option<u64>) -> Option<u32> {
        let allowed = match self.mode {
            Mode::Off => false,
            Mode::On => !cable,
            Mode::Force => true,
        };
        (allowed && suspend && now >= self.linger_until).then(|| sleep_seconds(now, alarm))
    }
    /// A sleep ended at `now`.
    pub fn woke(&mut self, now: u64) {
        self.linger_until = now + LINGER_MS;
    }
    /// Milliseconds until Power must look again, while sleeps may be due.
    pub fn next_ms(&self, now: u64, suspend: bool) -> Option<u64> {
        (self.mode != Mode::Off && suspend).then(|| self.linger_until.saturating_sub(now).clamp(1, 1_000))
    }
}

/// The hardware around a sleep.
pub trait Parts {
    /// How many parts the board gates while asleep (at most 32).
    fn parts(&self) -> usize;
    /// Turn part i off (false) or back on (true); false if it did not take.
    fn gate(&mut self, part: usize, on: bool) -> bool;
    /// Sleep `seconds`: the outcome, or None when the board cannot sleep.
    fn sleep(&mut self, seconds: u32) -> Option<Outcome>;
}

/// One sleep with its parts around it: parts gated in order, the sleep, the
/// gated ones restored in reverse. The bit mask of the parts it gated.
pub fn sleep_once(p: &mut impl Parts, seconds: u32) -> (Option<Outcome>, u32) {
    let n = p.parts().min(32);
    let mut gated = 0u32;
    for i in 0..n {
        if p.gate(i, false) {
            gated |= 1 << i;
        }
    }
    let outcome = p.sleep(seconds);
    for i in (0..n).rev() {
        if gated & (1 << i) != 0 {
            p.gate(i, true);
        }
    }
    (outcome, gated)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wake_sources() {
        assert_eq!(wake_bits(R12_PCM_TIMER), WAKE_TIMER);
        assert_eq!(wake_bits(R12_EINT), WAKE_KEY);
        assert_eq!(wake_bits(R12_EINT | R12_PCM_TIMER), WAKE_KEY);
        assert_eq!(wake_bits(R12_CONN2AP), WAKE_NETWORK);
        assert_eq!(wake_bits(R12_USB_CDSC), WAKE_TIMER);
        assert_eq!(wake_bits(0), 0);
    }

    #[test]
    fn automatic_sleeps() {
        let mut a = Auto::new();
        assert_eq!(a.due(10_000, true, false, None), None, "off by default");
        a.set(Mode::On, 0);
        assert_eq!(a.due(1_000, true, false, None), None, "the reply leaves first");
        assert_eq!(a.due(LINGER_MS, true, false, None), Some(HOUSEKEEPING_S));
        assert_eq!(a.due(LINGER_MS, true, true, None), None, "never on the cable");
        assert_eq!(a.due(LINGER_MS, false, false, None), None, "only when policy suspends");
        a.woke(100_000);
        assert_eq!(a.due(100_000 + LINGER_MS - 1, true, false, None), None);
        assert_eq!(a.next_ms(100_000, true), Some(1_000));
        assert_eq!(a.due(100_000 + LINGER_MS, true, false, Some(100_000 + LINGER_MS + 2_500)), Some(3));
        a.set(Mode::Force, 0);
        assert_eq!(a.due(LINGER_MS, true, true, None), Some(HOUSEKEEPING_S));
        a.set(Mode::Off, 0);
        assert_eq!(a.next_ms(LINGER_MS, true), None);
    }

    #[test]
    fn automatic_length() {
        assert_eq!(sleep_seconds(0, None), HOUSEKEEPING_S);
        assert_eq!(sleep_seconds(1_000, Some(3_500)), 3);
        assert_eq!(sleep_seconds(5_000, Some(4_000)), 1);
        assert_eq!(sleep_seconds(0, Some(10_000_000)), HOUSEKEEPING_S);
    }
}
