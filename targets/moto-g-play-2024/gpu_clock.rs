//! Runs the GPU at one of three steps: 320 MHz and 1,114.8 MHz from its own
//! PLL, 600 MHz from the separate GPLL0. Only the GPU service has these
//! registers, and only this file writes them.
//!
//! The PLL is retuned while the GPU runs from GPLL0, never under it. So 600
//! MHz is between the other two, and every change is one of four short moves:
//!
//!   320 <-> 600: move the mux. The PLL stays at 320.
//!   600 <-> top: retune the PLL, move the mux (and back in the other order).
//!
//! Where the clock is comes from the registers every time, never from a word
//! a crash may have left behind: a service that starts again reads the same
//! truth. Going up needs everything right. Going down needs nothing but the
//! registers: not the GPU's health, not its counters, not an expected PLL.
use super::governor::{Level, KHZ};
use super::{gpu_rate, mmio_r32, mmio_w32, relax, ticks, ticks_per_ms, Gpu};

const PLL: usize = 0x90000 / 4;
const CMD: usize = 0x9101c / 4;
const CFG: usize = CMD + 1;
const GMU: usize = 0x91124 / 4;
/// The branches that carry the clock to the core, in the order the loader
/// opens them (loader/gpu.c): the always-on side, then the core itself.
const BRANCHES: [usize; 2] = [0x910a4 / 4, 0x91054 / 4];
/// CFG: source and divider. The PLL, or GPLL0, both divided by one.
const OWN: u32 = 0x101;
const GPLL0: u32 = 0x501;
/// L and ALPHA of the PLL; it is divided by two after them.
const LOW: (u32, u32) = (33, 0x5555);
const HIGH: (u32, u32) = (116, 0x2000);
/// The first L that is faster than GPLL0 (63 * 19.2 / 2 = 604.8 MHz).
const FAST_L: u32 = 63;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum At {
    Step(Level),
    /// On GPLL0 with the PLL not at 320 MHz: between two moves.
    Between,
    /// On the PLL at a rate that is neither of ours, and maybe a fast one.
    Fast,
    /// Not registers this file knows. Never touched, never raised.
    Strange,
}

fn now() -> u32 { unsafe { ticks() } }
/// Ticks in `us`. The counter's rate is fixed; the service may not have asked
/// for it yet when a restart has to bring the clock down.
fn span(us: u32) -> u32 { (us * tpm()).div_ceil(1000) }
fn tpm() -> u32 { match unsafe { ticks_per_ms } { 0 => 19_200, t => t } }
fn delay(us: u32) {
    let start = now();
    while now().wrapping_sub(start) < span(us) { relax(); }
}
fn locked() -> bool {
    let bit = if mmio_r32(PLL + 7) & (1 << 16) != 0 { 29 } else { 31 };
    mmio_r32(PLL) & (1 << bit) != 0
}
fn tuned((l, alpha): (u32, u32)) -> bool {
    mmio_r32(PLL + 1) == l && mmio_r32(PLL + 2) == alpha && mmio_r32(PLL + 3) == 0x0100_0101 && locked()
}
/// Opens or closes the core's clock. While it is closed only this file's own
/// registers may be touched: a read of the GPU would never be answered. What
/// the GPU holds stays, and so do the PLL, the mux and the supplies.
pub fn feed(on: bool) {
    let mut moved = false;
    for i in 0..BRANCHES.len() {
        let r = BRANCHES[if on { i } else { BRANCHES.len() - 1 - i }];
        let was = mmio_r32(r);
        let next = if on { was | 1 } else { was & !1 };
        if next != was { mmio_w32(r, next); moved = true; }
    }
    // As the loader does for these two, whose status bit says nothing.
    if on && moved { delay(5); }
}
fn familiar() -> bool { mmio_r32(GMU) == 0x505 && mmio_r32(GMU - 1) & 1 == 0 }

pub fn at() -> At {
    if !familiar() { return At::Strange; }
    match mmio_r32(CFG) {
        // An update that never finished: the mux may be on either source.
        GPLL0 if mmio_r32(CMD) & 1 != 0 => At::Between,
        GPLL0 if tuned(LOW) => At::Step(1),
        GPLL0 => At::Between,
        OWN if mmio_r32(CMD) & 1 != 0 => At::Fast,
        OWN if tuned(LOW) => At::Step(0),
        OWN if tuned(HIGH) => At::Step(2),
        // Slower than GPLL0 and not ours: moving there would be a raise.
        OWN if mmio_r32(PLL + 1) < FAST_L => At::Strange,
        OWN => At::Fast,
        _ => At::Strange,
    }
}

/// What the CP's cycle counter says of a rate. Yes: two of eight readings are
/// within 3.5 MHz of it, in any order. At the top 0.6 us between reading the
/// counter and the time spoils a reading, so good and bad ones can alternate.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Heard { Yes, No, Nothing }
fn rate() -> Option<u32> {
    let a = gpu_rate::sample(mmio_r32, now).ok()?;
    while now().wrapping_sub(a.ticks) < span(200) { relax(); }
    let b = gpu_rate::sample(mmio_r32, now).ok()?;
    gpu_rate::rate(a, b, tpm()).ok().map(|r| r.khz)
}
fn hear(khz: u32, seen: &mut u32) -> Heard {
    let (mut yes, mut heard) = (0, false);
    for _ in 0..8 {
        let r = rate();
        *seen = r.unwrap_or(0);
        heard |= r.is_some();
        yes += u8::from(r.is_some_and(|r| r.abs_diff(khz) <= 3500));
        if yes == 2 { return Heard::Yes; }
    }
    if heard { Heard::No } else { Heard::Nothing }
}
/// Ask the mux for a source and wait, 1 ms at most, until it says it moved.
fn select(cfg: u32) -> bool {
    mmio_w32(CFG, cfg);
    if mmio_r32(CFG) != cfg { return false; }
    mmio_w32(CMD, mmio_r32(CMD) | 1);
    let start = now();
    while mmio_r32(CMD) & 1 != 0 {
        if now().wrapping_sub(start) > span(1000) { return false; }
        relax();
    }
    mmio_r32(CFG) == cfg
}
/// The stock order for a running Zonda PLL. The caller has heard GPLL0.
fn tune(to: (u32, u32)) -> bool {
    mmio_w32(PLL + 2, to.1);
    mmio_w32(PLL + 1, to.0);
    delay(5);
    let start = now();
    while !locked() {
        if now().wrapping_sub(start) > span(5000) { return false; }
        relax();
    }
    delay(100);
    tuned(to)
}
/// Down to 600 MHz with the PLL back at 320.
fn park(seen: &mut u32) -> bool {
    // Asked for even if CFG says so already: a service that died between the
    // two writes of `select` leaves a CFG the mux never took.
    if !select(GPLL0) { return false; }
    // Retuning under the GPU is the one thing that must not happen. Without
    // a counter the mux's own answer is what there is.
    if hear(KHZ[1], seen) == Heard::No { return false; }
    tuned(LOW) || tune(LOW)
}

#[derive(Clone, Copy, Default)]
pub struct Clock {
    /// The last rate heard, kHz; 0: the counter was not readable.
    pub khz: u32,
    /// Moves made, and moves that did not end where they should.
    pub moves: u32,
    pub failed: u32,
    /// What the last failed raise ended at, times ten million: the rate check
    /// (1: of 320 MHz, 2: of 600, 3: of the top; plus the kHz read there), 4:
    /// the PLL, 5: the mux, 6: the right to it went or the registers disagree.
    pub miss: u32,
    /// Failed raises in a row. At `GIVE_UP` nothing is raised until restart.
    strikes: u8,
    /// When the last one was; the next waits `RETRY_MS`.
    struck: Option<u32>,
    /// When a move down last failed. The next look comes `AGAIN_MS` later:
    /// callers are still served.
    stuck: Option<u32>,
}
const GIVE_UP: u8 = 3;
const RETRY_MS: u32 = 1000;
const AGAIN_MS: u32 = 50;

impl Clock {
    pub const fn new() -> Self { Self { khz: 0, moves: 0, failed: 0, miss: 0, strikes: 0, struck: None, stuck: None } }
    pub fn broken(&self) -> bool { self.strikes >= GIVE_UP }

    /// Before anything else in a new service: whatever a predecessor left, end
    /// at 320 MHz. A CFG it wrote and never applied reads like a finished move,
    /// so the mux is asked for it once more: the same source again changes nothing.
    pub fn settle(&mut self, gpu: &mut Gpu) -> bool {
        if at() == At::Step(0) { let _ = select(OWN); }
        self.go(gpu, 0, |_| false)
    }
    /// One pass towards `to`. `may(level)` is asked again before every write
    /// that makes the GPU faster. True: the clock is at `to`.
    pub fn go(&mut self, gpu: &mut Gpu, to: Level, may: impl Fn(Level) -> bool) -> bool {
        let mut from = at();
        // Asked once: `clock_idle` clears an error whose work has ended.
        let well = healthy(gpu);
        if from == At::Step(to) && (to == 0 || well) { return true; }
        if from == At::Strange { return false; }
        let up = matches!(from, At::Step(l) if l < to);
        if up {
            // The GPU is at rest and on the root everything else expects.
            if let Some(t) = self.struck {
                if now().wrapping_sub(t) < RETRY_MS * tpm() { return false; }
                self.struck = None;
            }
            if self.broken() || !may(to) || !well || !gpu.clock_idle() { return false; }
        } else if self.stuck.is_some_and(|t| now().wrapping_sub(t) < AGAIN_MS * tpm()) {
            return false;
        } else if !gpu.clock_idle() {
            // Work gets a while to end, then the clock goes down under it: the
            // supply still carries the faster step, and the mux switches
            // between two running sources.
            let _ = gpu.poll_rb_idle_ms(250);
        }
        self.moves = self.moves.wrapping_add(1);
        if up {
            let before = from;
            let miss = core::mem::replace(&mut self.miss, 60_000_000);
            let done = self.raise(from, to, &may);
            if done { (self.strikes, self.miss) = (0, miss); return true; }
            self.struck = Some(now());
            self.failed = self.failed.wrapping_add(1);
            from = at();
            // Nothing was written: a disturbed reading, or the right to it went.
            if from == At::Step(0) { return false; }
            self.strikes = self.strikes.saturating_add(u8::from(may(to)));
            // The same at 600 MHz, a step it had already earned: stay there,
            // unless it keeps happening or the right to 600 went too.
            if before == from && !self.broken() && may(1) && healthy(gpu) { self.khz = 0; return false; }
        }
        // Down, one move at a time. Also what an unfinished raise ends in, and
        // a step kept without the right to it. A top that was not reached ends
        // at 600 MHz: a frame rate a game can live with until the next try.
        let keep = up && to == 2 && !self.broken();
        let to = if up { 0 } else { to };
        if from != At::Step(1) && !park(&mut self.khz) {
            self.failed = self.failed.wrapping_add(1);
            self.stuck = Some(now());
            return false;
        }
        // `to` can be the top here: it was left because something was wrong.
        if (to != 0 || keep) && at() == At::Step(1) && well && healthy(gpu) && may(1) { self.stuck = None; return to == 1; }
        let done = select(OWN) && hear(KHZ[0], &mut self.khz) != Heard::No && at() == At::Step(0);
        self.failed = self.failed.wrapping_add(u32::from(!done));
        self.stuck = (!done).then(now);
        done && to == 0 && !up
    }
    fn did(&mut self, what: u32, yes: bool) -> bool {
        if !yes { self.miss = what * 10_000_000; }
        yes
    }
    fn sure(&mut self, check: u32, khz: u32) -> bool {
        let yes = hear(khz, &mut self.khz) == Heard::Yes;
        if !yes { self.miss = check * 10_000_000 + self.khz; }
        yes
    }
    fn raise(&mut self, from: At, to: Level, may: &impl Fn(Level) -> bool) -> bool {
        if from == At::Step(0) {
            // A counter that does not hear the present rate will not hear the next.
            if !self.sure(1, KHZ[0]) || !may(1) { return false; }
            if !self.did(5, select(GPLL0)) { return false; }
        }
        if !self.sure(2, KHZ[1]) || at() != At::Step(1) { return false; }
        if to == 1 { return may(1); }
        may(2) && self.did(4, tune(HIGH)) && mmio_r32(CFG) == GPLL0 && may(2)
            && self.did(5, select(OWN)) && self.sure(3, KHZ[2]) && at() == At::Step(2) && may(2)
    }
}
fn healthy(gpu: &mut Gpu) -> bool { gpu.lifetime_ready() && gpu.err_masked == 0 && gpu.smmu_fsr() == 0 }
