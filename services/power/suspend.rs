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
//! - What the supervisor's ten words say about a sleep (`outcome`).
//! - Automatic sleeps: refused until AUTO_AFTER sleeps in a row have come
//!   back in this boot (none has a failure between them), and each one ends
//!   by Power's next deadline and within MAX_SECONDS, which the SoC watchdog
//!   covers.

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
    /// 0 when it slept and came back; otherwise why not: REFUSED | the
    /// supervisor's result, DEFERRED, NO_SLEEP, or the kernel's failure bits
    /// (call i answered SMC_UNK, 0x100 the sleep was skipped) with
    /// NOT_RESUMED.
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

/// The supervisor refused (system/supervisor/suspend.h SUSPEND_REFUSED, or
/// no answer: 0xff): REFUSED | result.
pub const REFUSED: u32 = 0x100;
/// A deadline was due within a second (suspend.h SUSPEND_DEFERRED): no sleep.
pub const DEFERRED: u32 = REFUSED | 2;
/// A core the kernel parked for the sleep did not come back, or never
/// answered the park (suspend.h SUSPEND_LOST): a failure even when the
/// kernel's core resumed, and the supervisor refuses every later sleep.
pub const CORES_LOST: u32 = REFUSED | 3;
/// The PSCI call returned instead of the core resuming at the kernel's entry.
pub const NOT_RESUMED: u32 = 0x200;
/// A bring-up request that makes no sleep (the SSPM's commands alone).
pub const NO_SLEEP: u32 = 0x800;
/// The board has no sleep to make (Parts::sleep answered None). Bits 0-10
/// are the kernel's (power.h ELLIS_SLEEP_REPLY_FAILED; bit 10 the counter
/// went back) and 0x100, 0x200 and 0x800 the ones above.
pub const CANNOT_SLEEP: u32 = 0x1000;
/// power.h ELLIS_SLEEP_REPLY_FAILED's bit 9: the core resumed.
pub const KERNEL_RESUMED: u32 = 1 << 9;

/// A sleep's outcome from the supervisor's result and its ten words (suspend.h
/// suspend_sleep: [0-3] the kernel's reply, [4] the milliseconds the counter
/// advanced), the SPM's wake bits and raw status, and the power key's status.
pub fn outcome(result: u32, w: &[u32; 10], r12: u32, raw: u32, key: u32) -> Outcome {
    let refused = match result {
        0 => {
            let failed = w[3];
            (failed & !KERNEL_RESUMED) | if failed & KERNEL_RESUMED == 0 { NOT_RESUMED } else { 0 }
        }
        r => REFUSED | (r & 0xff),
    };
    let slept_ms = if result == 0 { w[4] } else { 0 };
    Outcome { refused, slept_ms, r12, raw, key }
}

/// The last RECORDS sleeps and the totals since boot.
pub struct Log {
    records: [Record; RECORDS],
    pub count: u32,
    pub failures: u32,
    /// Sleeps that came back.
    pub resumed: u32,
    /// Sleeps that came back since the last failure.
    pub streak: u32,
    /// Requests that made no sleep and are no failure: DEFERRED, NO_SLEEP.
    pub skipped: u32,
    pub asleep_ms: u64,
    pub woke_by: [u32; 4], // timer, key, network, other
}

impl Log {
    pub const fn new() -> Self {
        Self { records: [Record { seconds: 0, outcome: Outcome { refused: 0, slept_ms: 0, r12: 0, raw: 0, key: 0 }, at: 0, gated: 0 }; RECORDS], count: 0, failures: 0, resumed: 0, streak: 0, skipped: 0, asleep_ms: 0, woke_by: [0; 4] }
    }
    pub fn push(&mut self, r: Record) {
        self.records[self.count as usize % RECORDS] = r;
        self.count = self.count.wrapping_add(1);
        if matches!(r.outcome.refused, DEFERRED | NO_SLEEP) {
            self.skipped += 1;
            return;
        }
        if r.outcome.refused != 0 {
            self.failures += 1;
            self.streak = 0;
            return;
        }
        self.resumed += 1;
        self.streak = self.streak.saturating_add(1);
        self.asleep_ms += u64::from(r.outcome.slept_ms);
        let w = wake_bits(r.outcome.r12) | if r.outcome.key & 1 != 0 { WAKE_KEY } else { 0 };
        let slot = if w & WAKE_KEY != 0 { 1 } else if w & WAKE_NETWORK != 0 { 2 } else if r.outcome.r12 & R12_PCM_TIMER != 0 { 0 } else { 3 };
        self.woke_by[slot] += 1;
    }
    /// Enough sleeps in a row have come back for automatic ones (AUTO_AFTER).
    pub fn proven(&self) -> bool {
        self.streak >= AUTO_AFTER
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
    /// Which sleep (power.h's `how`: 0 the factory kernel's, 1-4 bring-up),
    /// or HOW_SSPM: the SSPM's commands alone. This run's only; an automatic
    /// sleep is always 0.
    pub how: u32,
}

/// `power suspend S N sspm`: no sleep, the SSPM's two commands alone.
pub const HOW_SSPM: u32 = 5;

impl Run {
    pub const fn idle() -> Self {
        Self { seconds: 0, left: 0, next_at: 0, how: 0 }
    }
    /// `power suspend S N [how]`: false for a length, count or kind out of
    /// range. N = 0 stops a run.
    pub fn start(&mut self, seconds: u32, count: u32, how: u32, now: u64) -> bool {
        if count == 0 {
            *self = Self::idle();
            return true;
        }
        if seconds == 0 || seconds > MAX_SECONDS || count > 255 || how > HOW_SSPM {
            return false;
        }
        *self = Self { seconds, left: count, next_at: now + START_MS, how };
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

/// The longest sleep (system/supervisor/suspend.h SUSPEND_MAX_S, which
/// refuses longer ones): the SoC watchdog, armed at 31 s for every sleep,
/// resets a phone whose sleep does not come back. With nothing due the
/// system wakes this often and sleeps again.
pub const MAX_SECONDS: u32 = 25;

/// The length of an automatic sleep: until Power's alarm (rounded down to a
/// second, so the system is up by then), at most MAX_SECONDS; None when the
/// alarm is less than a second away (no sleep). The supervisor shortens it
/// further to the earliest deadline of any other process.
pub fn sleep_seconds(now: u64, alarm: Option<u64>) -> Option<u32> {
    match alarm {
        Some(at) => {
            let s = at.saturating_sub(now) / 1000;
            (s >= 1).then(|| s.min(u64::from(MAX_SECONDS)) as u32)
        }
        None => Some(MAX_SECONDS),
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
/// Sleeps in a row that must come back in this boot before automatic sleeps
/// are accepted: the 20 cycles the bring-up asks of a kernel before sleeps
/// are made unasked. None has passed on the phone yet.
pub const AUTO_AFTER: u32 = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Auto {
    pub mode: Mode,
    linger_until: u64,
}

impl Auto {
    pub const fn new() -> Self {
        Self { mode: Mode::Off, linger_until: 0 }
    }
    /// `proven`: AUTO_AFTER sleeps in a row have come back in this boot
    /// (Log::proven). Until then only Off is accepted (false): each sleep
    /// that does not come back costs a watchdog reset.
    pub fn set(&mut self, mode: Mode, now: u64, proven: bool) -> bool {
        if mode != Mode::Off && !proven {
            return false;
        }
        self.mode = mode;
        // A change of mode waits like a wake, so its reply leaves first.
        self.linger_until = now + LINGER_MS;
        true
    }
    /// The length of the sleep to make now, if one is due: `suspend` is
    /// policy's decision (Snapshot::suspended), `cable` whether VBUS is in.
    pub fn due(&self, now: u64, suspend: bool, cable: bool, alarm: Option<u64>) -> Option<u32> {
        let allowed = match self.mode {
            Mode::Off => false,
            Mode::On => !cable,
            Mode::Force => true,
        };
        if !(allowed && suspend && now >= self.linger_until) {
            return None;
        }
        sleep_seconds(now, alarm)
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
        assert!(!a.set(Mode::On, 0, false) && !a.set(Mode::Force, 0, false), "not before the sleeps came back");
        assert_eq!(a.mode, Mode::Off);
        assert!(a.set(Mode::Off, 0, false));
        assert!(a.set(Mode::On, 0, true));
        assert_eq!(a.due(1_000, true, false, None), None, "the reply leaves first");
        assert_eq!(a.due(LINGER_MS, true, false, None), Some(MAX_SECONDS));
        assert_eq!(a.due(LINGER_MS, true, true, None), None, "never on the cable");
        assert_eq!(a.due(LINGER_MS, false, false, None), None, "only when policy suspends");
        a.woke(100_000);
        assert_eq!(a.due(100_000 + LINGER_MS - 1, true, false, None), None);
        assert_eq!(a.next_ms(100_000, true), Some(1_000));
        assert_eq!(a.due(100_000 + LINGER_MS, true, false, Some(100_000 + LINGER_MS + 2_500)), Some(2));
        assert_eq!(a.due(100_000 + LINGER_MS, true, false, Some(100_000 + LINGER_MS + 900)), None, "Power is due first");
        assert!(a.set(Mode::Force, 0, true));
        assert_eq!(a.due(LINGER_MS, true, true, None), Some(MAX_SECONDS));
        a.set(Mode::Off, 0, true);
        assert_eq!(a.next_ms(LINGER_MS, true), None);
    }

    #[test]
    fn automatic_length() {
        assert_eq!(sleep_seconds(0, None), Some(MAX_SECONDS));
        assert_eq!(sleep_seconds(1_000, Some(3_500)), Some(2));
        assert_eq!(sleep_seconds(1_000, Some(1_999)), None);
        assert_eq!(sleep_seconds(5_000, Some(4_000)), None);
        assert_eq!(sleep_seconds(0, Some(10_000_000)), Some(MAX_SECONDS));
    }
}
