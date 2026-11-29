//! Suspend to RAM's decisions (services/power/suspend.rs, shipped): the order
//! of the parts around a sleep, the cable's run of sleeps, the record, and
//! what woke the SoC. The board is a fake: parts that log their gating and a
//! sleep that reports what the SPM would. The sleep itself (the supervisor,
//! the kernel's power operations, the monitor) is checked by
//! targets/moto-g-pure/test_ellis_smc.c and on the phone.
use crate::power;
use crate::suspend::*;

#[derive(Default)]
struct Fake {
    parts: usize,
    stuck: Vec<usize>,
    events: Vec<(usize, bool)>,
    /// The parts that were off while the board slept.
    off_while_asleep: Vec<usize>,
    sleeps: Vec<u32>,
    refuse: bool,
    r12: u32,
}
impl Parts for Fake {
    fn parts(&self) -> usize {
        self.parts
    }
    fn gate(&mut self, part: usize, on: bool) -> bool {
        if self.stuck.contains(&part) {
            return false;
        }
        self.events.push((part, on));
        true
    }
    fn sleep(&mut self, seconds: u32) -> Option<Outcome> {
        self.sleeps.push(seconds);
        let mut off = Vec::new();
        for i in 0..self.parts {
            let last = self.events.iter().rev().find(|e| e.0 == i);
            if last.is_some_and(|e| !e.1) {
                off.push(i);
            }
        }
        self.off_while_asleep = off;
        if self.refuse {
            return Some(Outcome { refused: 2, ..Outcome::default() });
        }
        Some(Outcome { refused: 0, slept_ms: seconds * 1000, r12: self.r12, raw: self.r12, key: 0 })
    }
}

#[test]
fn parts_are_gated_in_order_and_restored_in_reverse() {
    let mut f = Fake { parts: 4, r12: R12_PCM_TIMER, ..Fake::default() };
    let (o, gated) = sleep_once(&mut f, 10);
    assert_eq!(o.unwrap().slept_ms, 10_000);
    assert_eq!(gated, 0b1111);
    assert_eq!(f.off_while_asleep, [0, 1, 2, 3]);
    assert_eq!(f.events, [(0, false), (1, false), (2, false), (3, false), (3, true), (2, true), (1, true), (0, true)]);
    // A part that would not gate stays as it was and is not "restored"; the
    // others still are, and a refused sleep restores them all the same.
    let mut f = Fake { parts: 3, stuck: vec![1], refuse: true, ..Fake::default() };
    let (o, gated) = sleep_once(&mut f, 5);
    assert_eq!(o.unwrap().refused, 2);
    assert_eq!(gated, 0b101);
    assert_eq!(f.events, [(0, false), (2, false), (2, true), (0, true)]);
    // The handset today gates nothing itself: the sleep alone.
    let mut f = Fake::default();
    assert_eq!(sleep_once(&mut f, 1).1, 0);
    assert!(f.events.is_empty() && f.sleeps == [1]);
}

#[test]
fn a_run_of_sleeps_for_the_cable() {
    let mut run = Run::idle();
    assert_eq!(run.next_ms(0), None);
    assert!(!run.start(0, 3, 0, 0) && !run.start(MAX_SECONDS + 1, 3, 0, 0) && !run.start(10, 256, 0, 0));
    // A sleep the watchdog would not cover is refused before it reaches the
    // supervisor (which refuses it too), and so is an unknown kind.
    assert!(!run.start(26, 1, 0, 0) && !run.start(300, 1, 0, 0) && !run.start(5, 1, HOW_SSPM + 1, 0));
    assert!(run.start(10, 3, 0, 1_000));
    // The first waits for the reply to leave over USB.
    assert_eq!(run.due(1_000), None);
    assert_eq!(run.next_ms(1_000), Some(START_MS));
    let mut f = Fake { r12: R12_PCM_TIMER, ..Fake::default() };
    let mut log = Log::new();
    let mut now = 1_000;
    let mut slept = 0;
    while let Some(ms) = run.next_ms(now) {
        now += ms;
        let seconds = run.due(now).expect("due when Power is woken for it");
        let (o, gated) = sleep_once(&mut f, seconds);
        now += u64::from(o.unwrap().slept_ms);
        log.push(Record { seconds, outcome: o.unwrap(), at: now as u32, gated });
        run.done(now);
        slept += 1;
        // Awake between two sleeps, long enough for the Mac to see USB again.
        if run.left > 0 {
            assert_eq!(run.next_ms(now), Some(AWAKE_MS));
        }
    }
    assert_eq!(slept, 3);
    assert_eq!(f.sleeps, [10, 10, 10]);
    assert_eq!((log.count, log.failures, log.asleep_ms, log.woke_by), (3, 0, 30_000, [3, 0, 0, 0]));
    // Stopping a run.
    assert!(run.start(5, 9, 3, now) && run.how == 3 && run.start(0, 0, 0, now));
    assert_eq!(run.next_ms(now), None);
    assert_eq!(run.how, 0, "a bring-up kind lasts for its run only");
}

#[test]
fn the_record_keeps_the_last_sleeps() {
    let mut log = Log::new();
    for i in 0..(RECORDS as u32 + 5) {
        let refused = if i % 10 == 9 { 0x200 } else { 0 };
        let r12 = if i % 3 == 0 { R12_EINT } else { R12_PCM_TIMER };
        log.push(Record { seconds: i + 1, outcome: Outcome { refused, slept_ms: 1000, r12, raw: 0, key: 0 }, at: i, gated: 0 });
    }
    assert_eq!(log.count, RECORDS as u32 + 5);
    assert_eq!(log.failures, 3);
    assert_eq!(log.recent(0).unwrap().seconds, RECORDS as u32 + 5);
    assert_eq!(log.recent(RECORDS - 1).unwrap().seconds, 6);
    assert_eq!(log.recent(RECORDS), None);
    assert_eq!(log.asleep_ms, 34_000);
    assert_eq!(log.woke_by[0] + log.woke_by[1], 34);
}

#[test]
fn what_woke_the_soc() {
    // The bits policy.rs acts on: a user's key brings the screen back, a
    // timer or the network only the CPU.
    assert_eq!(WAKE_KEY, power::WAKE_KEY);
    assert_eq!(WAKE_TIMER, power::WAKE_TIMER);
    assert_eq!(WAKE_NETWORK, power::WAKE_NETWORK);
    assert_eq!(wake_bits(R12_PCM_TIMER), power::WAKE_TIMER);
    assert_eq!(wake_bits(R12_EINT), power::WAKE_KEY);
    assert_eq!(wake_bits(R12_KP_IRQ | R12_PCM_TIMER), power::WAKE_KEY);
    assert_eq!(wake_bits(R12_CONN2AP), power::WAKE_NETWORK);
    assert_eq!(wake_bits(R12_USB_CDSC), power::WAKE_TIMER);
    assert_eq!(wake_bits(0), 0);
    // An automatic sleep lasts until Power's alarm, at most what the watchdog covers.
    assert_eq!(sleep_seconds(0, None), Some(MAX_SECONDS));
    assert_eq!(sleep_seconds(1_000, Some(9_001)), Some(8));
    assert_eq!(sleep_seconds(1_000, Some(61_001)), Some(MAX_SECONDS));
    assert_eq!(sleep_seconds(1_000, Some(1_500)), None, "the alarm is due first");
}

/// The supervisor's ten words (system/supervisor/suspend.h suspend_sleep)
/// with the kernel's reply first (power.h ELLIS_SLEEP_REPLY_*).
fn words(failed: u32, ms: u32) -> [u32; 10] {
    [0, 0, 0x3ff, failed, ms, 0, 0, 4, 5, 1]
}

#[test]
fn what_the_supervisor_said_about_a_sleep() {
    // Came back: the kernel's "resumed" bit is success, not a failure.
    let o = outcome(0, &words(KERNEL_RESUMED, 5_012), R12_PCM_TIMER, 0x1, 0);
    assert_eq!((o.refused, o.slept_ms, o.r12), (0, 5_012, R12_PCM_TIMER));
    // The PSCI call returned instead (no power-down).
    assert_eq!(outcome(0, &words(0, 1), 0, 0, 0).refused, NOT_RESUMED);
    // The monitor refused the suspend arguments (call 1), so the sleep was skipped.
    assert_eq!(outcome(0, &words(1 << 1 | 1 << 8, 0), 0, 0, 0).refused, NOT_RESUMED | 1 << 1 | 1 << 8);
    // The supervisor refused, or deferred for a deadline; no answer at all.
    assert_eq!(outcome(1, &words(KERNEL_RESUMED, 9), 0, 0, 0), Outcome { refused: REFUSED | 1, ..Outcome::default() });
    assert_eq!(outcome(2, &words(0, 0), 0, 0, 0).refused, DEFERRED);
    assert_eq!(outcome(0xff, &words(0, 0), 0, 0, 0).refused, REFUSED | 0xff);

    // The record: a sleep that came back counts its time and its wake; a
    // deferral or the SSPM probe is no failure; the rest are.
    let mut log = Log::new();
    let record = |o: Outcome| Record { seconds: 5, outcome: o, at: 0, gated: 0 };
    log.push(record(outcome(0, &words(KERNEL_RESUMED, 5_000), R12_PCM_TIMER, 0, 0)));
    log.push(record(outcome(0, &words(KERNEL_RESUMED, 2_000), R12_EINT, 0, 1)));
    log.push(record(outcome(2, &words(0, 0), 0, 0, 0)));
    log.push(record(Outcome { refused: NO_SLEEP, ..Outcome::default() }));
    log.push(record(outcome(0, &words(0, 1), 0, 0, 0)));
    assert_eq!((log.count, log.resumed, log.skipped, log.failures), (5, 2, 2, 1));
    assert_eq!((log.asleep_ms, log.woke_by), (7_000, [1, 1, 0, 0]));

    // Eight cores: the kernel's core resumed, but a core it parked did not
    // come back (suspend.h SUSPEND_LOST). That is a failure, not a sleep that
    // came back, and it ends any streak.
    let lost = outcome(3, &words(KERNEL_RESUMED, 5_000), R12_PCM_TIMER, 0, 0);
    assert_eq!((lost.refused, lost.slept_ms), (CORES_LOST, 0));
    let mut log = Log::new();
    log.push(record(outcome(0, &words(KERNEL_RESUMED, 5_000), R12_PCM_TIMER, 0, 0)));
    log.push(record(lost));
    assert_eq!((log.resumed, log.failures, log.streak), (1, 1, 0));
    // The board's "cannot sleep" is not the kernel's bit 10 (the counter
    // went back), which outcome() passes on.
    assert_eq!(outcome(0, &words(KERNEL_RESUMED | 1 << 10, 5), 0, 0, 0).refused, 1 << 10);
    assert_eq!(CANNOT_SLEEP & (0x7ff | NO_SLEEP), 0);
}

#[test]
fn automatic_sleeps_wait_for_twenty_sleeps_in_a_row() {
    let mut a = Auto::new();
    assert!(!a.set(Mode::On, 0, false) && !a.set(Mode::Force, 0, false));
    assert_eq!(a.due(60_000, true, false, None), None);
    // One sleep that came back is not enough, nor 19, nor 20 with a failure
    // between them (a deferral or the SSPM probe is neither).
    let back = Record { seconds: 5, outcome: outcome(0, &words(KERNEL_RESUMED, 5_000), R12_PCM_TIMER, 0, 0), at: 0, gated: 0 };
    let failed = Record { outcome: outcome(0, &words(0, 1), 0, 0, 0), ..back };
    let deferred = Record { outcome: outcome(2, &words(0, 0), 0, 0, 0), ..back };
    let mut log = Log::new();
    log.push(back);
    assert!(!log.proven());
    for _ in 0..18 {
        log.push(back);
    }
    log.push(failed);
    log.push(back);
    assert_eq!((log.resumed, log.streak), (20, 1));
    assert!(!log.proven() && !a.set(Mode::On, 0, log.proven()));
    for i in 0..AUTO_AFTER - 1 {
        log.push(if i == 5 { deferred } else { back });
    }
    assert_eq!(log.streak, AUTO_AFTER - 1);
    log.push(back);
    assert!(log.proven());
    // Then: on, never on the cable, each sleep by the alarm.
    assert!(a.set(Mode::On, 0, log.proven()));
    assert_eq!(a.due(60_000, true, false, Some(70_400)), Some(10));
    assert_eq!(a.due(60_000, true, true, None), None);
    assert_eq!(a.due(60_000, true, false, None), Some(MAX_SECONDS));
    assert!(a.set(Mode::Off, 60_000, false), "off is always accepted");
    assert_eq!(a.due(120_000, true, false, None), None);
}
