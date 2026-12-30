//! gpu_clock.rs on a model of the clock controller. The model fails a test by
//! itself when the PLL is retuned under the GPU, a register that is not the
//! clock's is written, or the GPU runs faster than was allowed.
#![allow(unused_unsafe, non_upper_case_globals, dead_code)]
use std::cell::RefCell;
use std::panic::{catch_unwind, AssertUnwindSafe};

#[path = "../../services/gpu/governor.rs"]
mod governor;
#[path = "gpu_ceiling.rs"]
mod gpu_ceiling;
#[path = "gpu_clock.rs"]
mod gpu_clock;
#[path = "gpu_rate.rs"]
mod gpu_rate;
use gpu_clock::{at, feed, At, Clock};

const ticks_per_ms: u32 = 19_200;
const PLL: usize = 0x90000 / 4;
const CMD: usize = 0x9101c / 4;
const CFG: usize = CMD + 1;
const GMU: usize = 0x91124 / 4;
const CX: usize = 0x910a4 / 4;
const GX: usize = 0x91054 / 4;

struct Model {
    l: u32, alpha: u32, user: u32, locked: bool, relock: u32,
    cfg: u32, cmd: u32, gmu: u32,
    /// What the mux really passes, whatever CFG says.
    own: bool,
    time: u32, cycles: u64, writes: u32,
    /// The step of the last write: staying is not a raise.
    step: u8,
    /// The highest step allowed now.
    ceiling: u8,
    /// The process dies at this write.
    dies: Option<u32>,
    /// The branches to the core, always-on side first.
    cx: u32, gx: u32,
    stuck_mux: bool, never_locks: bool, no_counter: bool, deaf: Option<u32>,
    /// `deaf` ends after this many ticks. The top alone reads wrong.
    deaf_for: u32, deaf_top: bool,
    /// Above this rate the end of every other reading comes 1 us late.
    late: Option<u32>, reads: u32,
}
thread_local!(static M: RefCell<Model> = RefCell::new(Model::new()));
fn m<T>(f: impl FnOnce(&mut Model) -> T) -> T { M.with(|m| f(&mut m.borrow_mut())) }
impl Model {
    fn new() -> Self {
        Self { l: 33, alpha: 0x5555, user: 0x0100_0101, locked: true, relock: 0, cfg: 0x101, cmd: 0, gmu: 0x505, own: true,
            time: u32::MAX - 5_000, cycles: 1 << 40, writes: 0, step: 0, ceiling: 2, dies: None, cx: 0x4220 | 1, gx: 0x4220 | 1, stuck_mux: false, never_locks: false,
            no_counter: false, deaf: None, deaf_for: u32::MAX, deaf_top: false, late: None, reads: 0 }
    }
    fn khz(&self) -> u32 { if self.own { ((self.l as u64 * 65536 + self.alpha as u64) * 9600 / 65536) as u32 } else { 600_000 } }
    fn pass(&mut self, ticks: u32) {
        self.time = self.time.wrapping_add(ticks);
        let khz = if self.deaf_top && self.khz() > 1_000_000 { 900_000 } else { self.khz() };
        self.cycles += u64::from(self.deaf.unwrap_or(khz)) * u64::from(ticks) / 19_200;
        self.deaf_for = self.deaf_for.saturating_sub(ticks);
        if self.deaf_for == 0 { self.deaf = None; }
        self.relock = self.relock.saturating_sub(ticks);
        if self.relock == 0 && !self.never_locks { self.locked = true; }
    }
}
fn ticks() -> u32 { m(|m| { m.pass(1); m.time }) }
fn relax() { m(|m| m.pass(192)) }
fn mmio_r32(r: usize) -> u32 {
    m(|m| match r {
        PLL => (m.locked as u32) << 31,
        _ if r == PLL + 1 => m.l,
        _ if r == PLL + 2 => m.alpha,
        _ if r == PLL + 3 => m.user,
        _ if r == PLL + 7 => 0,
        CMD => m.cmd,
        CFG => m.cfg,
        GMU => m.gmu,
        _ if r == GMU - 1 => 0,
        CX => m.cx,
        GX => m.gx,
        _ if m.cx & m.gx & 1 == 0 => panic!("read of {r:#x} with the core's clock closed"),
        gpu_rate::SELECT => 0,
        gpu_rate::CONTROL => !m.no_counter as u32,
        gpu_rate::LOW => {
            let cycles = m.cycles;
            // Two samples make a reading: every fourth ends a late one.
            if m.late.is_some_and(|khz| m.khz() > khz) {
                m.reads += 1;
                if m.reads % 4 == 2 { m.time = m.time.wrapping_add(19); }
            }
            cycles as u32
        }
        gpu_rate::HIGH => (m.cycles >> 32) as u32,
        _ => panic!("read of {r:#x}"),
    })
}
struct Dies;
fn mmio_w32(r: usize, v: u32) {
    let dies = m(|m| {
        if m.dies == Some(m.writes) { return true; }
        m.writes += 1;
        match r {
            _ if r == PLL + 1 || r == PLL + 2 => {
                assert!(!m.own, "the PLL is retuned under the GPU");
                if r == PLL + 1 { m.l = v } else { m.alpha = v }
                (m.locked, m.relock) = (false, 1000);
            }
            CX => { assert!(v & 1 != 0 || m.gx & 1 == 0, "the core outlives its always-on side"); m.cx = v }
            GX => { assert!(m.cx & 1 != 0); m.gx = v }
            CFG => m.cfg = v,
            CMD => {
                assert_eq!(v, 1);
                m.cmd = 1;
                if !m.stuck_mux {
                    let own = m.cfg == 0x101;
                    assert!(!own || m.locked, "the mux moves to an unlocked PLL");
                    (m.own, m.cmd) = (own, 0);
                }
            }
            _ => panic!("write of {r:#x}"),
        }
        // Asked right before each such write (the ceiling closes between).
        let step = match m.khz() { ..=320_100 => 0, ..=600_000 => 1, _ => 2 };
        assert!(step <= m.ceiling.max(m.step), "{} kHz above step {}", m.khz(), m.ceiling);
        m.step = step;
        false
    });
    if dies { std::panic::resume_unwind(Box::new(Dies)); }
}

pub struct Gpu { ready: bool, err_masked: u32, fsr: u32, busy: bool }
impl Gpu {
    fn ok() -> Self { Self { ready: true, err_masked: 0, fsr: 0, busy: false } }
    fn lifetime_ready(&self) -> bool { self.ready }
    fn smmu_fsr(&mut self) -> u32 { self.fsr }
    /// As the real one: an error whose work has ended is cleared.
    fn clock_idle(&mut self) -> bool { if !self.busy { self.err_masked = 0; } self.ready && !self.busy }
    fn poll_rb_idle_ms(&mut self, ms: u32) -> bool { if self.busy { m(|m| m.pass(ms * 19_200)); } !self.busy }
}
fn may(l: u8) -> bool { m(|m| l <= m.ceiling) }
fn reset() { M.with(|m| *m.borrow_mut() = Model::new()) }
fn at_base() -> bool { at() == At::Step(0) && m(|m| m.own && m.khz().abs_diff(320_000) < 100) }
/// Puts the model at `l`, by the shipped moves.
fn begin(l: u8) -> Clock {
    reset();
    let mut c = Clock::new();
    assert!(c.go(&mut Gpu::ok(), l, may) && at() == At::Step(l));
    m(|m| m.writes = 0);
    c
}

#[test]
fn every_step_reaches_every_other() {
    for from in 0..3 {
        for to in 0..3 {
            let mut c = begin(from);
            assert!(c.go(&mut Gpu::ok(), to, may), "{from} to {to}");
            assert_eq!((at(), c.failed), (At::Step(to), 0));
            let khz = m(|m| m.khz());
            assert!(khz.abs_diff(governor::KHZ[to as usize]) < 100, "{khz}");
            assert_eq!(m(|m| m.writes == 0), from == to);
        }
    }
}
#[test]
fn a_service_that_dies_at_any_write_is_followed_by_one_at_the_base() {
    let mut deaths = 0;
    for from in 0..3 {
        for to in 0..3 {
            for n in 0.. {
                let mut c = begin(from);
                m(|m| m.dies = Some(n));
                if catch_unwind(AssertUnwindSafe(|| c.go(&mut Gpu::ok(), to, may))).is_ok() { break; }
                deaths += 1;
                // The new one has no ceiling yet, and the GPU is not up. The
                // reset may also have left the counter off.
                for no_counter in [false, true] {
                    let held = m(|m| (m.l, m.alpha, m.cfg, m.cmd, m.own, m.locked, m.relock));
                    m(|m| { (m.dies, m.ceiling, m.no_counter) = (None, 0, no_counter); });
                    let mut off = Gpu { ready: false, ..Gpu::ok() };
                    let done = Clock::new().settle(&mut off);
                    assert!(done && at_base(), "{from} to {to}, write {n}: {:?}", at());
                    m(|m| { (m.l, m.alpha, m.cfg, m.cmd, m.own, m.locked, m.relock) = held; m.step = 2; });
                }
            }
        }
    }
    assert!(deaths > 20, "{deaths}");
}
#[test]
fn a_step_above_the_ceiling_is_not_begun() {
    for (from, ceiling) in [(0, 0), (0, 1), (1, 1)] {
        let mut c = begin(from);
        m(|m| m.ceiling = ceiling);
        assert!(!c.go(&mut Gpu::ok(), 2, may) && m(|m| m.writes) == 0 && at() == At::Step(from));
    }
}
#[test]
fn a_ceiling_that_closes_at_any_moment_ends_at_the_base() {
    for to in 1..3u8 {
        for n in 0.. {
            let mut c = begin(0);
            let asked = std::cell::Cell::new(0);
            let done = c.go(&mut Gpu::ok(), to, |l| {
                if asked.get() == n { m(|m| m.ceiling = 0); }
                asked.set(asked.get() + 1);
                may(l)
            });
            if asked.get() <= n { assert!(done); break; }
            assert!(!done && at_base(), "to {to}, question {n}: {:?}", at());
            assert!(!c.broken());
        }
    }
}
#[test]
fn a_mux_that_does_not_move_is_left_low_and_retried_slowly() {
    let mut c = begin(0);
    m(|m| m.stuck_mux = true);
    assert!(!c.go(&mut Gpu::ok(), 2, may));
    assert!(m(|m| m.own && m.l == 33), "still 320 MHz");
    assert_eq!(at(), At::Between, "nobody may take it for 600 MHz");
    m(|m| m.writes = 0);
    for _ in 0..100 { c.go(&mut Gpu::ok(), 0, may); }
    assert!(m(|m| m.writes) <= 6, "{} writes", m(|m| m.writes));
    m(|m| { m.stuck_mux = false; m.pass(60 * 19_200); });
    assert!(c.go(&mut Gpu::ok(), 0, may) && at_base());
    // At the top: nothing is retuned while the GPU may still be on the PLL.
    for no_counter in [false, true] {
        let mut c = begin(2);
        m(|m| (m.stuck_mux, m.no_counter) = (true, no_counter));
        assert!(!c.go(&mut Gpu::ok(), 0, may));
        assert_eq!(m(|m| (m.own, m.l)), (true, 116));
        m(|m| { m.stuck_mux = false; m.cmd = 0; m.pass(60 * 19_200); });
        assert!(c.go(&mut Gpu::ok(), 0, may) && at_base());
    }
}
#[test]
fn a_pll_that_does_not_lock_is_never_used_and_given_up() {
    let mut c = begin(0);
    m(|m| m.never_locks = true);
    for _ in 0..10 {
        assert!(!c.go(&mut Gpu::ok(), 2, may));
        assert_ne!(at(), At::Step(2));
        m(|m| m.pass(1100 * 19_200));
    }
    assert!(!m(|m| m.own), "600 MHz runs without that PLL");
    m(|m| m.never_locks = false);
    m(|m| m.pass(60 * 19_200));
    assert!(c.go(&mut Gpu::ok(), 0, may) && at_base());
}
#[test]
fn a_rate_that_is_not_heard_is_not_kept_and_three_are_enough() {
    let mut c = begin(1);
    let mut tries = 0;
    for _ in 0..20 {
        let before = m(|m| m.writes);
        // Right until the PLL is retuned, wrong afterwards.
        let done = c.go(&mut Gpu::ok(), 2, |l| { if m(|m| m.l) == 116 { m(|m| m.deaf = Some(900_000)); } may(l) });
        assert!(!done);
        m(|m| m.deaf = None);
        m(|m| m.pass(1100 * 19_200));
        assert!(c.go(&mut Gpu::ok(), 0, may) && at_base());
        if m(|m| m.writes) > before + 6 { tries += 1; }
    }
    assert_eq!((tries, c.broken()), (3, true));
}
#[test]
fn a_disturbed_reading_at_600_keeps_600_and_three_do_not() {
    let mut c = begin(1);
    for n in 1..4u32 {
        m(|m| (m.writes, m.deaf) = (0, Some(500_000)));
        assert!(!c.go(&mut Gpu::ok(), 2, may));
        m(|m| m.deaf = None);
        assert_eq!(c.miss / 10_000_000, 2);
        if n < 3 { assert_eq!((at(), m(|m| m.writes), c.failed), (At::Step(1), 0, n)); }
        m(|m| m.pass(1100 * 19_200));
    }
    assert!(c.broken() && at_base());
    // One, and then it works: forgotten.
    let mut c = begin(1);
    m(|m| m.deaf = Some(500_000));
    assert!(!c.go(&mut Gpu::ok(), 2, may));
    m(|m| { m.deaf = None; m.pass(1100 * 19_200); });
    assert!(c.go(&mut Gpu::ok(), 2, may) && at() == At::Step(2));
    // The right to 600 went during the reading: down.
    let mut c = begin(1);
    m(|m| m.deaf = Some(500_000));
    let asked = std::cell::Cell::new(0);
    c.go(&mut Gpu::ok(), 2, |l| { asked.set(asked.get() + 1); if asked.get() > 1 { m(|m| m.ceiling = 0); } may(l) });
    assert_eq!(m(|m| m.own), true);
}
#[test]
fn a_top_that_is_not_reached_ends_at_600_until_the_third_time() {
    let faults: [(u32, fn(&mut Model, bool)); 2] = [(3, |m, on| m.deaf_top = on), (4, |m, on| m.never_locks = on)];
    for (what, fault) in faults {
        for from in 0..2 {
            let mut c = begin(from);
            for n in 1..4 {
                m(|m| fault(m, true));
                assert!(!c.go(&mut Gpu::ok(), 2, may));
                assert_eq!(c.miss / 10_000_000, what);
                m(|m| fault(m, false));
                m(|m| m.pass(1100 * 19_200));
                // A PLL that does not lock cannot be parked at once either.
                if what == 4 { c.go(&mut Gpu::ok(), if n < 3 { 1 } else { 0 }, may); }
                assert_eq!(at(), At::Step((n < 3) as u8), "{what} from {from}, try {n}");
            }
            assert!(c.broken());
        }
        // Without the right to 600 any more: 320 MHz.
        let mut c = begin(1);
        m(|m| fault(m, true));
        c.go(&mut Gpu::ok(), 2, |l| { if m(|m| m.l) == 116 { m(|m| m.ceiling = 0); } may(l) });
        m(|m| fault(m, false));
        m(|m| m.pass(1100 * 19_200));
        assert!(c.go(&mut Gpu::ok(), 0, may) && at_base());
        // One miss, then a raise that works: all is forgotten but the record.
        let mut c = begin(1);
        m(|m| fault(m, true));
        assert!(!c.go(&mut Gpu::ok(), 2, may));
        m(|m| fault(m, false));
        m(|m| m.pass(1100 * 19_200));
        for _ in 0..2 { c.go(&mut Gpu::ok(), 2, may); }
        assert_eq!((at(), c.miss / 10_000_000), (At::Step(2), what));
    }
}
#[test]
fn one_wrong_reading_of_five_changes_nothing() {
    for (from, to) in [(0, 1), (0, 2), (1, 2)] {
        let mut c = begin(from);
        m(|m| (m.deaf, m.deaf_for) = (Some(450_000), 3_840));
        assert!(c.go(&mut Gpu::ok(), to, may) && at() == At::Step(to));
        assert_eq!((c.failed, c.miss), (0, 0));
    }
}
#[test]
fn good_readings_need_not_follow_each_other() {
    for from in 0..2 {
        let mut c = begin(from);
        m(|m| m.late = Some(1_000_000));
        assert!(c.go(&mut Gpu::ok(), 2, may) && at() == At::Step(2));
        assert_eq!((c.failed, c.miss), (0, 0));
        assert!(m(|m| m.reads) >= 6, "a late reading came between the good ones");
    }
}
#[test]
fn without_a_counter_nothing_goes_up_and_everything_comes_down() {
    let mut c = begin(0);
    m(|m| m.no_counter = true);
    assert!(!c.go(&mut Gpu::ok(), 1, may) && m(|m| m.writes) == 0);
    for from in 1..3 {
        let mut c = begin(from);
        m(|m| m.no_counter = true);
        assert!(c.go(&mut Gpu::ok(), 0, may) && at_base());
    }
}
#[test]
fn a_broken_or_busy_gpu_comes_down_and_never_goes_up() {
    let broken: [fn(&mut Gpu); 4] = [|g| g.ready = false, |g| g.err_masked = 4, |g| g.fsr = 2, |g| g.busy = true];
    for breaks in broken {
        let new = || { let mut g = Gpu::ok(); breaks(&mut g); g };
        let mut c = begin(0);
        assert!(!c.go(&mut new(), 2, may) && m(|m| m.writes) == 0);
        for from in 1..3 {
            let mut c = begin(from);
            assert!(c.go(&mut new(), 0, may) && at_base());
        }
        // Broken at a step it was allowed: also down.
        if !new().busy {
            for l in 1..3 {
                let mut c = begin(l);
                assert!(!c.go(&mut new(), l, may) && at_base());
            }
        }
    }
}
#[test]
fn registers_it_does_not_know_are_not_touched() {
    let strange: [fn(&mut Model); 5] = [|m| m.gmu = 0x501, |m| m.cfg = 0x301, |m| m.cfg = 0x102, |m| m.l = 40, |m| m.user = 0];
    for (i, change) in strange.into_iter().enumerate() {
        reset();
        m(change);
        for to in 0..3 { assert!(!Clock::new().go(&mut Gpu::ok(), to, may), "{i}"); }
        assert_eq!((m(|m| m.writes), at()), (0, At::Strange), "{i}");
    }
    // An unknown rate that may be too fast is parked and brought home.
    reset();
    m(|m| (m.l, m.step) = (90, 2));
    assert_eq!(at(), At::Fast);
    assert!(Clock::new().settle(&mut Gpu { ready: false, ..Gpu::ok() }) && at_base());
}
/// `rest` and `wake` of the service (gpu_governor.rs) around its sleep.
#[test]
fn a_closed_clock_opens_as_it_was() {
    for l in 0..3 {
        let mut c = begin(l);
        feed(true);
        assert_eq!(m(|m| m.writes), 0, "open already");
        feed(false);
        assert_eq!((m(|m| (m.cx, m.gx)), at()), ((0x4220, 0x4220), At::Step(l)));
        assert!(catch_unwind(|| mmio_r32(gpu_rate::LOW)).is_err());
        feed(false);
        assert_eq!(m(|m| m.writes), 2, "closed already");
        feed(true);
        assert_eq!((m(|m| (m.cx, m.gx)), at()), ((0x4221, 0x4221), At::Step(l)));
        assert!(c.go(&mut Gpu::ok(), 2 - l, may) && at() == At::Step(2 - l));
    }
    // A service that ended half way is followed by one that opens both.
    for (cx, gx) in [(0x4221, 0x4220), (0x4220, 0x4220)] {
        begin(0);
        m(|m| (m.cx, m.gx) = (cx, gx));
        feed(true);
        assert!(Clock::new().settle(&mut Gpu::ok()) && at_base());
    }
}
