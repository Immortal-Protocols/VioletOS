//! The phone's motor, played for "haptic KIND" in /dev/violet/sys (apps/lib/violet/src/haptic.rs)
//! and for the system's own moments (an application landing in its tile).
//!
//! The patterns are the design's (tokens::haptic: ms on, off, on ...), sent as they are. Power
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
//! The design's rule for signals close together (src/motion/haptics.js, os/interactions.js ›
//! haptics.gap): never two within 40 ms, unless the later one is stronger (commit over press over
//! tick). Beyond it, no more than sixty a second whatever the ranks. A pattern that is let
//! through replaces one still playing (Power).
//!
//! The first signal of a boot asks Power for the motor's state, once, and waits for the answer
//! (a few hundred microseconds): the log then says whether the motor was found and what was read.
//!
//! Host tests: `rustc --edition=2021 --test -O runtime/open/haptic.rs` (the parts that call
//! Runtime are left out of the test build).

/// The pattern of a signal, ms on, off, on ... (tokens::haptic), or None for an unknown name.
pub fn pattern(kind: &str) -> Option<&'static [u16]> {
    Some(match kind {
        "tick" => &[4],
        "press" => &[8],
        "commit" => &[12],
        "success" => &[10, 40, 10],
        "warning" => &[20, 60, 20],
        "error" => &[30, 40, 30, 40, 30],
        _ => return None,
    })
}

/// How strong a signal is, for the gap rule (src/motion/haptics.js RANK).
pub fn rank(kind: &str) -> u8 {
    match kind {
        "tick" => 1,
        "press" => 2,
        "commit" => 3,
        "success" | "warning" => 4,
        "error" => 5,
        _ => 0,
    }
}

/// os/interactions.js › haptics.gap.
pub const GAP_NS: u64 = 40_000_000;
/// At most this many a second, sustained.
pub const PER_SECOND: u64 = 60;
/// A burst of this many may come together (each stronger than the last).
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
            if now_ns.saturating_sub(last) < GAP_NS && rank <= self.last_rank {
                return false;
            }
        }
        if self.due_ns > now_ns + (BURST - 1) * INTERVAL_NS {
            return false;
        }
        self.due_ns = self.due_ns.max(now_ns) + INTERVAL_NS;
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
        self.0[..4] == *b"VIB1"
    }
    /// 1 ready, 2 no motor (the reads did not match), 3 a write failed.
    pub fn state(&self) -> u8 {
        self.0[4]
    }
}

/// One log line: the state, why not, and every byte read (ff: not read).
impl core::fmt::Display for Report {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        let r = &self.0;
        match r[4] {
            1 => write!(f, "ready, PM6125 GPIO9 (APID 0x9c) verified")?,
            2 => {
                write!(f, "none, never written: ")?;
                match r[5] {
                    1 => write!(f, "APID {:#04x} register {:#04x} unread", r[6], r[7])?,
                    2 => write!(f, "APID {:#04x} is not a GPIO (type {:#04x})", r[6], r[7])?,
                    3 => write!(f, "APID {:#04x} is not an LV/MV GPIO (subtype {:#04x})", r[6], r[7])?,
                    w => write!(f, "why {}", w)?,
                }
            }
            3 => {
                write!(f, "verified, but not driven: ")?;
                match r[5] {
                    4 => write!(f, "the arbiter did not complete a write to APID 0x9c register {:#04x} (status {})", r[6], r[7])?,
                    5 => write!(f, "APID 0x9c register {:#04x} read back {:02x}", r[6], r[7])?,
                    w => write!(f, "why {}", w)?,
                }
            }
            s => write!(f, "state {}", s)?,
        }
        write!(f, "; type 93..9d")?;
        for b in &r[8..19] {
            write!(f, " {:02x}", b)?;
        }
        write!(f, "; subtype")?;
        for b in &r[19..30] {
            write!(f, " {:02x}", b)?;
        }
        write!(
            f,
            "; 9c mode {:02x} source {:02x} en {:02x} vin {:02x} out {:02x} pull {:02x}; 94 mode {:02x} source {:02x} out {:02x} en {:02x}",
            r[30], r[31], r[32], r[33], r[36], r[37], r[34], r[35], r[38], r[39]
        )
    }
}

#[cfg(not(test))]
mod lane {
    use super::{encode, pattern, rank, Limiter, Report};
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
        let r = super::super::request_with(EXECUTE, POWER, POWER_HAPTIC, 0);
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
        let mut m = Message::new(EXECUTE, POWER, value);
        m.data = data;
        let r = m.call(sys::SLOT_RUNTIME);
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
#[cfg(not(test))]
pub fn play(kind: &str) -> bool {
    lane::play(kind)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: u64 = 1_000_000;

    #[test]
    fn the_design_patterns() {
        // tokens/motion.json › haptic, faceplate 6c4c3f4.
        assert_eq!(pattern("tick"), Some(&[4][..]));
        assert_eq!(pattern("press"), Some(&[8][..]));
        assert_eq!(pattern("commit"), Some(&[12][..]));
        assert_eq!(pattern("success"), Some(&[10, 40, 10][..]));
        assert_eq!(pattern("warning"), Some(&[20, 60, 20][..]));
        assert_eq!(pattern("error"), Some(&[30, 40, 30, 40, 30][..]));
        assert_eq!(pattern("buzz"), None);
        for k in ["tick", "press", "commit", "success", "warning", "error"] {
            let p = pattern(k).unwrap();
            assert!(p.len() <= 8 && p.len() % 2 == 1, "{k}: at most eight steps, ending on");
            assert!(rank(k) > 0);
        }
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
        assert!(l.admit(rank("commit"), 45 * MS), "stronger: through, and it replaces the tick");
        assert!(!l.admit(rank("press"), 50 * MS), "weaker than the commit");
        assert!(!l.admit(rank("commit"), 60 * MS), "as strong");
        assert!(l.admit(rank("error"), 61 * MS));
        assert!(l.admit(rank("press"), 101 * MS), "the gap after the error");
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
        r[..8].copy_from_slice(b"VIB1\x01\x00\x00\x00");
        r[8] = 0x01;
        r[9..18].fill(0x10);
        r[19] = 0x08;
        r[20..29].fill(0x10);
        r[30..40].copy_from_slice(&[0x10, 0x00, 0x80, 0x01, 0x90, 0x00, 0x01, 0x05, 0x02, 0x80]);
        let rep = Report(r);
        assert!(rep.known());
        assert_eq!(
            format!("{rep}"),
            "ready, PM6125 GPIO9 (APID 0x9c) verified; type 93..9d 01 10 10 10 10 10 10 10 10 10 ff; \
             subtype 08 10 10 10 10 10 10 10 10 10 ff; 9c mode 10 source 00 en 80 vin 01 out 01 pull 05; \
             94 mode 90 source 00 out 02 en 80"
        );
        r[4..8].copy_from_slice(&[2, 2, 0x9a, 0x21]);
        assert!(format!("{}", Report(r)).starts_with("none, never written: APID 0x9a is not a GPIO (type 0x21); type"));
        r[4..8].copy_from_slice(&[3, 4, 0x44, 4]);
        assert!(format!("{}", Report(r)).starts_with("verified, but not driven: the arbiter did not complete a write to APID 0x9c register 0x44 (status 4); type"));
        r[4..8].copy_from_slice(&[3, 5, 0x40, 0x01]);
        assert!(format!("{}", Report(r)).starts_with("verified, but not driven: APID 0x9c register 0x40 read back 01; type"));
        assert!(!Report([0; 40]).known());
    }
}
