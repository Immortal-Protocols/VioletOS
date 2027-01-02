//! The phone's motor, played for "haptic KIND" in /dev/violet/sys (apps/lib/violet/src/haptic.rs)
//! and for the system's own moments (an application landing in its tile).
//!
//! The patterns are shared with the app library (ms on, off, on ...). Power
//! plays them (services/power/motor.rs, PM6125 GPIO9 on the handset) once it has checked, every
//! boot, that the PMIC peripheral it would switch is that GPIO, and as its motor can (motor.rs
//! `ERM`: the handset's eccentric-mass motor needs each pulse longer and each pause longer than
//! the design's, which assume a motor that starts and stops at once); where it is not, or there
//! is no motor, this does nothing.
//!
//! Nothing waits on the motor. The request goes out on Power's lane like the power key's
//! question (power.rs `power_tick`), and stands in for it: Power answers it with a reading of the
//! key (protocol.rs POWER_HAPTIC), which `power_tick` takes on its next pass as it would its own
//! answer. So the lane is never held against the key, and the reply is never waited for. Only
//! when the key's question is still with Power does a haptic wait for that answer first, as every
//! request on the lane does (mod.rs `key_settle`).
//!
//! A signal starts no sooner than 16 ms after the previous one, even if stronger. From
//! 16 to 40 ms, only a stronger one plays (commit over press over tick). The sustained
//! rate stays capped at sixty per second. Power replaces a pattern still playing.
//!
//! The first signal of a boot asks Power for the motor's state, once, and waits for the answer
//! (a few hundred microseconds): the log then says whether the motor was found and what was read.
//!
//! Host tests: `rustc --edition=2021 --test -O runtime/open/haptic.rs` (the parts that call
//! Runtime are left out of the test build).

#[path = "../../apps/lib/violet/src/haptic/waveform.rs"]
mod waveform;
use waveform::waveform;

/// Milliseconds on, off, on for a supported signal.
pub fn pattern(kind: &str) -> Option<&'static [u16]> {
    waveform(kind).map(|signal| signal.steps)
}

/// Strength for the gap rule, or zero for an unknown signal.
pub fn rank(kind: &str) -> u8 {
    waveform(kind).map_or(0, |signal| signal.rank)
}

/// Minimum interval between any two waveforms, across all apps and the system.
const MIN_GAP_NS: u64 = 16_000_000;
/// os/interactions.js › haptics.gap.
pub const GAP_NS: u64 = 40_000_000;
/// At most this many a second, sustained.
pub const PER_SECOND: u64 = 60;
/// Short-term allowance for the sustained rate, subject to the minimum interval.
pub const BURST: u64 = 5;
const INTERVAL_NS: u64 = 1_000_000_000 / PER_SECOND;

/// Which signals are played.
#[derive(Clone, Copy, Debug)]
pub struct Limiter {
    last_ns: Option<u64>,
    last_rank: u8,
    /// The rate's virtual clock (GCRA): when the next signal would be on time.
    due_ns: u64,
}

impl Limiter {
    pub const fn new() -> Self {
        Limiter { last_ns: None, last_rank: 0, due_ns: 0 }
    }

    /// Whether a signal of `rank` at `now_ns` is played (and counted).
    pub fn admit(&mut self, rank: u8, now_ns: u64) -> bool {
        if let Some(last) = self.last_ns {
            let elapsed = now_ns.saturating_sub(last);
            if elapsed < MIN_GAP_NS || (elapsed < GAP_NS && rank <= self.last_rank) {
                return false;
            }
        }
        if self.due_ns > now_ns.saturating_add((BURST - 1) * INTERVAL_NS) {
            return false;
        }
        self.due_ns = self.due_ns.max(now_ns).saturating_add(INTERVAL_NS);
        self.last_ns = Some(now_ns);
        self.last_rank = rank;
        true
    }
}

/// The request's value and data: POWER_HAPTIC | steps, the steps as little-endian u16 ms
/// (protocol.rs). At most eight steps.
pub fn encode(steps: &[u16]) -> (u32, [u8; 32]) {
    let steps = &steps[..steps.len().min(8)];
    let mut data = [0u8; 32];
    for (i, s) in steps.iter().enumerate() {
        data[2 * i..2 * i + 2].copy_from_slice(&s.to_le_bytes());
    }
    (0xa00 | steps.len() as u32, data)
}

/// Power's report on the motor (services/power/motor.rs `Survey::report`): the reply's data
/// then its tail.
pub struct Report(pub [u8; 40]);

impl Report {
    pub fn known(&self) -> bool {
        self.0[..4] == *b"VIB2"
    }
    /// 1 ready, 2 no motor (the reads did not match), 3 a write failed.
    pub fn state(&self) -> u8 {
        self.0[4]
    }
}

/// The pin a report is about, by its PPID: "PM6125 GPIO9 (PPID 0x0c8)".
#[cfg(not(small_catalog))]
struct PinName(u16);
#[cfg(not(small_catalog))]
impl core::fmt::Display for PinName {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        if (0x0c0..=0x0c8).contains(&self.0) {
            write!(f, "PM6125 GPIO{} (PPID {:#05x})", self.0 - 0x0bf, self.0)
        } else {
            write!(f, "PPID {:#05x}", self.0)
        }
    }
}

/// One log line: the state, why not, the APID the table gives the pin, and every byte read
/// (ff: not read), and the level last read back when there is one.
#[cfg(not(small_catalog))]
impl core::fmt::Display for Report {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        let r = &self.0;
        let motor = r[8];
        let found = u16::from_le_bytes([r[9], r[10]]);
        let pin = PinName(u16::from_le_bytes([r[25], r[26]]));
        match r[4] {
            1 => write!(f, "ready, the arbiter's table gives {} APID {:#04x} alone", pin, found)?,
            2 => {
                write!(f, "none, never written: ")?;
                match (r[5], r[6], r[7]) {
                    (1, a, v) => write!(f, "APID {:#04x} register {:#04x} unread", a, v)?,
                    (2, a, v) => write!(f, "APID {:#04x} is not a GPIO (type {:#04x})", a, v)?,
                    (3, a, v) => write!(f, "APID {:#04x} is not an LV/MV GPIO (subtype {:#04x})", a, v)?,
                    (6, 0, 0xff) => write!(f, "the SPMI arbiter's version unread")?,
                    (6, 0, v) => write!(f, "the SPMI arbiter is not a v5 (version {:#04x}......)", v)?,
                    (6, 1, v) => write!(f, "the SPMI arbiter's APID count {} (none, unread, or past the page mapped)", v)?,
                    (6, _, v) => write!(f, "the arbiter's table entry for APID {:#04x} unread", v)?,
                    (7, _, _) => write!(f, "no APID in the arbiter's table is {}", pin)?,
                    (8, a, v) => write!(f, "{} APIDs in the arbiter's table are {}, the first {:#04x}", v, pin, a)?,
                    (9, lo, hi) => write!(
                        f,
                        "the arbiter's table gives {} APID {:#04x}, but this build maps APID {:#04x}'s pages",
                        pin,
                        u16::from(hi) << 8 | u16::from(lo),
                        motor
                    )?,
                    (w, _, _) => write!(f, "why {}", w)?,
                }
            }
            3 => {
                write!(f, "verified, but not driven: ")?;
                match r[5] {
                    4 => write!(f, "the arbiter did not complete a write to APID {:#04x} register {:#04x} (status {})", motor, r[6], r[7])?,
                    5 => write!(f, "APID {:#04x} register {:#04x} read back {:02x}", motor, r[6], r[7])?,
                    w => write!(f, "why {}", w)?,
                }
            }
            s => write!(f, "state {}", s)?,
        }
        write!(
            f,
            "; APID {:#04x} entry {:#010x}; type {:02x} subtype {:02x} mode {:02x} vin {:02x} pull {:02x} source {:02x} out {:02x} en {:02x}",
            motor,
            u32::from_le_bytes([r[13], r[14], r[15], r[16]]),
            r[17], r[18], r[19], r[20], r[21], r[22], r[23], r[24]
        )?;
        if r[27] != 0xff {
            write!(f, "; level now {:02x}", r[27])?;
        }
        Ok(())
    }
}

/// Power's second report (GET POWER_HAPTIC|1, services/power/motor.rs `Arbiter::report`): the
/// SPMI arbiter's version and features word, and every APID of a PM6125 GPIO in its table.
#[cfg(not(small_catalog))]
pub struct Table {
    pub version: u32,
    pub features: u32,
    pub words: [u8; 40],
}

/// One log line: the arbiter, how many APIDs were searched, and the GPIO block by APID.
#[cfg(not(small_catalog))]
impl core::fmt::Display for Table {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        let w = &self.words;
        write!(f, "SPMI arbiter version {:#010x}, ", self.version)?;
        if self.features == u32::MAX {
            write!(f, "APIDs unread")?;
        } else {
            write!(f, "{} APIDs", self.features & 0x7ff)?;
        }
        write!(f, ", {} searched; PM6125 GPIOs by APID:", u16::from_le_bytes([w[38], w[39]]))?;
        let kept = usize::from(w[1]).min(12);
        if kept == 0 {
            write!(f, " none")?;
        }
        for i in 0..kept {
            let r = &w[2 + 3 * i..5 + 3 * i];
            write!(f, " {:02x}>GPIO{}", u16::from_le_bytes([r[0], r[1]]), i32::from(r[2]) - 0xbf)?;
        }
        if usize::from(w[0]) > kept {
            write!(f, " (and {} more)", usize::from(w[0]) - kept)?;
        }
        Ok(())
    }
}

// (9 Dec) the 32-bit QEMU image has one 1 MiB catalog window and no motor: no lane to Power, no reports
#[cfg(all(not(test), not(small_catalog)))]
mod lane {
    use super::{encode, pattern, rank, Limiter, Report, Table};
    use super::super::services::{self, Service};
    use super::super::sys;
    use crate::protocol::*;

    const _: () = assert!(POWER_HAPTIC == 0xa00, "encode's value");

    #[derive(Clone, Copy, PartialEq)]
    enum Motor {
        Unasked,
        Ready,
        Absent,
    }
    struct State {
        motor: Motor,
        limiter: Limiter,
    }
    // The serve loop is the only thread.
    static mut STATE: State = State { motor: Motor::Unasked, limiter: Limiter::new() };

    fn report(r: &Message) -> Report {
        let mut b = [0u8; 40];
        b[..32].copy_from_slice(&r.data);
        b[32..].copy_from_slice(&r.tail);
        Report(b)
    }

    /// Once a boot: does Power play patterns, and is there a motor? Logged.
    fn ask() -> Motor {
        let r = super::super::request_with(super::super::services::rt::EXECUTE_POWER, POWER_HAPTIC, 0);
        if r.op == BUSY {
            // The lane was taken for a moment: asked again with the next signal.
            return Motor::Unasked;
        }
        if r.op == DENIED || r.op == INVALID {
            crate::log!("motor: haptics do not reach Power ({}): Runtime's broker (runtime/process.rs) or an older Power", r.op);
            return Motor::Absent;
        }
        let rep = report(&r);
        if !rep.known() {
            crate::log!("motor: Power does not play haptics here (op {})", r.op);
            return Motor::Absent;
        }
        // The arbiter's table as the gate read it: which pin each APID reaches.
        let t = super::super::request_with(super::super::services::rt::GET_POWER, POWER_HAPTIC | 1, 0);
        if t.op == OK {
            let mut words = [0u8; 40];
            words[..32].copy_from_slice(&t.data);
            words[32..].copy_from_slice(&t.tail);
            crate::log!("motor: {}", Table { version: t.value, features: t.arg, words });
        } else {
            crate::log!("motor: the arbiter's table not reported (op {})", t.op);
        }
        crate::log!("motor: {}", rep);
        if rep.state() == 1 { Motor::Ready } else { Motor::Absent }
    }

    pub fn play(kind: &str) -> bool {
        let Some(steps) = pattern(kind) else { return false };
        let s = unsafe { &mut *core::ptr::addr_of_mut!(STATE) };
        if s.motor == Motor::Unasked {
            s.motor = ask();
        }
        if s.motor != Motor::Ready {
            return false;
        }
        if !s.limiter.admit(rank(kind), sys::now_ns()) {
            return true;
        }
        // The key's question, if out, is answered first (kept for `power_tick`).
        super::super::key_settle();
        let (value, data) = encode(steps);
        let mut m = services::rt::EXECUTE_POWER.of(value);
        *m.data_mut() = data;
        let r = services::call(m);
        if r.op != OK {
            return false;
        }
        // Power's answer is a reading of the key: `power_tick` takes it as its own.
        unsafe { *core::ptr::addr_of_mut!(super::super::KEY_TICKET) = Some(r.value) };
        true
    }
}

/// Play `kind` on the motor, without waiting for it. False when it is unknown or there is no
/// motor to play it on; true also when the gap rule let it pass by.
#[cfg(all(not(test), not(small_catalog)))]
pub fn play(kind: &str) -> bool {
    lane::play(kind)
}
#[cfg(all(not(test), small_catalog))]
pub fn play(_kind: &str) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: u64 = 1_000_000;

    #[test]
    fn the_detents_reach_power_as_distinct_waveforms() {
        for (kind, steps) in [
            ("tick", &[4][..]),
            ("snap", &[8]),
            ("confirm", &[12]),
            ("success", &[10, 40, 10]),
            ("warning", &[20, 60, 20]),
            ("error", &[30, 40, 30]),
        ] {
            let (value, data) = encode(pattern(kind).unwrap());
            assert_eq!(value, 0xa00 | steps.len() as u32);
            let mut expected = [0u8; 32];
            for (i, &ms) in steps.iter().enumerate() {
                expected[i * 2] = ms;
            }
            assert_eq!(data, expected, "{kind}");
        }
        assert_eq!(waveform("buzz"), None);
        assert!(rank("tick") < rank("press") && rank("press") < rank("commit") && rank("commit") < rank("error"));
    }

    #[test]
    fn encode_is_what_power_decodes() {
        let (value, data) = encode(&[30, 40, 30, 40, 30]);
        assert_eq!(value, 0xa05);
        assert_eq!(&data[..10], &[30, 0, 40, 0, 30, 0, 40, 0, 30, 0]);
        assert!(data[10..].iter().all(|&b| b == 0));
        let (value, data) = encode(&[300]);
        assert_eq!((value, &data[..2]), (0xa01, &[0x2c, 0x01][..]));
        assert_eq!(encode(&[1; 12]).0, 0xa08, "never more than eight");
    }

    #[test]
    fn the_gap_drops_a_later_signal_unless_it_is_stronger() {
        let mut l = Limiter::new();
        assert!(l.admit(rank("tick"), 0));
        assert!(!l.admit(rank("tick"), 10 * MS), "a second tick 10 ms on");
        assert!(!l.admit(rank("tick"), 39 * MS));
        assert!(l.admit(rank("tick"), 40 * MS), "40 ms on");
        assert!(!l.admit(rank("commit"), 56 * MS - 1), "inside the minimum interval");
        assert!(l.admit(rank("commit"), 56 * MS), "stronger at exactly 16 ms");
        assert!(!l.admit(rank("press"), 72 * MS), "weaker than the commit");
        assert!(!l.admit(rank("commit"), 80 * MS), "as strong");
        assert!(l.admit(rank("error"), 81 * MS));
        assert!(l.admit(rank("press"), 121 * MS), "the gap after the error");
    }

    #[test]
    fn even_rising_bursts_start_only_one_pattern_per_16_ms() {
        let mut limiter = Limiter::new();
        let mut played = Vec::new();
        for ms in 0..=64 {
            for kind in ["tick", "snap", "confirm", "success", "error"] {
                if limiter.admit(rank(kind), ms * MS) {
                    played.push((ms, kind));
                }
            }
        }
        assert_eq!(played, [(0, "tick"), (16, "snap"), (32, "confirm"), (48, "success"), (64, "error")]);
    }

    #[test]
    fn a_dropped_signal_does_not_move_the_gap() {
        let mut l = Limiter::new();
        assert!(l.admit(1, 0));
        for t in [10, 20, 30] {
            assert!(!l.admit(1, t * MS));
        }
        assert!(l.admit(1, 40 * MS), "counted from the last one played, as the design does");
    }

    #[test]
    fn never_more_than_sixty_a_second() {
        // Signals each stronger than the last pass the gap; the rate still holds.
        let mut l = Limiter::new();
        let mut played = 0;
        let mut t = 0;
        for i in 0..1000u64 {
            // A stream at 1 kHz whose ranks climb within each gap.
            if l.admit((i % 5) as u8 + 1, t) {
                played += 1;
            }
            t += MS;
        }
        assert!(played <= PER_SECOND + BURST, "{played} in one second");
        // A steady tick every 50 ms: twenty a second, all played.
        let mut l = Limiter::new();
        assert!((0..20).all(|i| l.admit(1, i * 50 * MS)));
    }

    #[test]
    fn the_report_line() {
        let mut r = [0xffu8; 40];
        r[..8].copy_from_slice(b"VIB2\x01\x00\x00\x00");
        r[8] = 0x2f;
        r[9..13].copy_from_slice(&[0x2f, 0, 1, 0]);
        r[13..17].copy_from_slice(&0x0000_c800u32.to_le_bytes());
        r[17..25].copy_from_slice(&[0x10, 0x10, 0x00, 0x01, 0x05, 0x00, 0x01, 0x80]);
        r[25..27].copy_from_slice(&0x0c8u16.to_le_bytes());
        let rep = Report(r);
        assert!(rep.known());
        assert_eq!(
            format!("{rep}"),
            "ready, the arbiter's table gives PM6125 GPIO9 (PPID 0x0c8) APID 0x2f alone; APID 0x2f entry 0x0000c800; \
             type 10 subtype 10 mode 00 vin 01 pull 05 source 00 out 01 en 80"
        );
        assert!(!Report([0; 40]).known());
        let mut line = |why: [u8; 4]| {
            r[4..8].copy_from_slice(&why);
            let s = format!("{}", Report(r));
            s[..s.find("; APID 0x2f entry").unwrap()].to_string()
        };
        assert_eq!(line([2, 2, 0x2f, 0x21]), "none, never written: APID 0x2f is not a GPIO (type 0x21)");
        assert_eq!(line([3, 4, 0x44, 4]), "verified, but not driven: the arbiter did not complete a write to APID 0x2f register 0x44 (status 4)");
        assert_eq!(line([3, 5, 0x40, 0x01]), "verified, but not driven: APID 0x2f register 0x40 read back 01");
        // The arbiter's table refusing (motor.rs WHY_ARBITER, WHY_ABSENT, WHY_TWICE, WHY_ELSEWHERE).
        assert_eq!(line([2, 7, 0, 0]), "none, never written: no APID in the arbiter's table is PM6125 GPIO9 (PPID 0x0c8)");
        assert_eq!(line([2, 8, 0x2f, 2]), "none, never written: 2 APIDs in the arbiter's table are PM6125 GPIO9 (PPID 0x0c8), the first 0x2f");
        assert_eq!(line([2, 9, 0x9c, 0]), "none, never written: the arbiter's table gives PM6125 GPIO9 (PPID 0x0c8) APID 0x9c, but this build maps APID 0x2f's pages");
        assert_eq!(line([2, 6, 0, 0x70]), "none, never written: the SPMI arbiter is not a v5 (version 0x70......)");
        assert_eq!(line([2, 6, 0, 0xff]), "none, never written: the SPMI arbiter's version unread");
        assert_eq!(line([2, 6, 1, 0xff]), "none, never written: the SPMI arbiter's APID count 255 (none, unread, or past the page mapped)");
        assert_eq!(line([2, 6, 2, 0x10]), "none, never written: the arbiter's table entry for APID 0x10 unread");
    }

    #[test]
    fn the_cameras_dvdd_line() {
        // Power's answer to Camera (services/power/motor.rs DVDD_PIN), as on the phone's table.
        let mut r = [0xffu8; 40];
        r[..8].copy_from_slice(b"VIB2\x01\x00\x00\x00");
        r[8] = 0x95;
        r[9..13].copy_from_slice(&[0x95, 0, 1, 0]);
        r[13..17].copy_from_slice(&0x0000_c000u32.to_le_bytes());
        r[17..25].copy_from_slice(&[0x10, 0x11, 0x00, 0x01, 0x04, 0x00, 0x01, 0x00]);
        r[25..28].copy_from_slice(&[0xc0, 0x00, 0x80]);
        assert_eq!(
            format!("{}", Report(r)),
            "ready, the arbiter's table gives PM6125 GPIO1 (PPID 0x0c0) APID 0x95 alone; APID 0x95 entry 0x0000c000; \
             type 10 subtype 11 mode 00 vin 01 pull 04 source 00 out 01 en 00; level now 80"
        );
        r[4..8].copy_from_slice(&[2, 9, 0x94, 0]);
        r[27] = 0xff;
        assert!(format!("{}", Report(r)).starts_with(
            "none, never written: the arbiter's table gives PM6125 GPIO1 (PPID 0x0c0) APID 0x94, but this build maps APID 0x95's pages; "
        ));
        r[4..8].copy_from_slice(&[3, 5, 0x44, 0x00]);
        r[27] = 0x00;
        assert!(format!("{}", Report(r)).starts_with("verified, but not driven: APID 0x95 register 0x44 read back 00; "));
        assert_eq!(format!("{}", PinName(0x204)), "PPID 0x204");
    }

    #[test]
    fn the_table_line() {
        // As Power reports the phone's table (motor.rs tests `the_table_report`).
        let mut words = [0xffu8; 40];
        let block: [(u8, u8); 10] = [(0x2d, 0xc1), (0x2e, 0xc5), (0x2f, 0xc8), (0x8a, 0xc6), (0x95, 0xc0), (0x96, 0xc2), (0x97, 0xc3), (0x98, 0xc4), (0x99, 0xc6), (0x9a, 0xc7)];
        words[0] = 10;
        words[1] = 10;
        for (i, (a, p)) in block.iter().enumerate() {
            words[2 + 3 * i..5 + 3 * i].copy_from_slice(&[*a, 0, *p]);
        }
        words[38..40].copy_from_slice(&256u16.to_le_bytes());
        let t = Table { version: 0x5001_0000, features: 0x100, words };
        assert_eq!(
            format!("{t}"),
            "SPMI arbiter version 0x50010000, 256 APIDs, 256 searched; PM6125 GPIOs by APID: 2d>GPIO2 2e>GPIO6 2f>GPIO9 \
             8a>GPIO7 95>GPIO1 96>GPIO3 97>GPIO4 98>GPIO5 99>GPIO7 9a>GPIO8"
        );
        words[0] = 14;
        let t = Table { version: 0x5001_0000, features: 0x100, words };
        assert!(format!("{t}").ends_with("9a>GPIO8 (and 4 more)"));
        let mut none = [0xffu8; 40];
        none[..2].copy_from_slice(&[0, 0]);
        none[38..40].copy_from_slice(&[0, 0]);
        let t = Table { version: u32::MAX, features: u32::MAX, words: none };
        assert_eq!(format!("{t}"), "SPMI arbiter version 0xffffffff, APIDs unread, 0 searched; PM6125 GPIOs by APID: none");
    }
}
