//! The Bluetooth service's random generator seed (process.rs): timer jitter
//! across yields, gathered at the services' priority, never above it, in
//! parts of at most BUDGET_MS, and only after a request has been answered.
//!
//! The service serves the Open Runtime at 150 (supervisor.c
//! OPEN_EVENT_PRIORITY) on core 0, the core USB Diagnostics, Runtime and
//! the supervisor itself share at 100 (and Storage and Radio, with fewer
//! than four cores: system/supervisor/service_core.h). A yield
//! there gives the core only to another thread of the same priority: a
//! gather of up to entropy.rs MAX_SAMPLES yields at 150 keeps every one of
//! them off the core for as long as it runs, and gathers no jitter from
//! them either. So the gather steps down to the services' priority, where
//! each yield lets them run, and comes back up; the supervisor gives the
//! service its own TCB for this (BT_SLOT_TCB, allowed up to 150). If it
//! cannot step down it does not gather: the generator stays unseeded and
//! pairing waits, rather than the core being held.
//!
//! At 100 a yield can cost a whole timeslice: the handset kernel is not
//! MCS (KernelIsMCS off, 5 ticks of 2 ms), so a thread there that does not
//! block runs 10 ms before the service gets the core back. A gather of
//! MAX_SAMPLES yields would then take minutes, and the Open Runtime, whose
//! next call waits for it, with it (and with the Open Runtime the
//! watchdog's kicks through Display and Touch). So a part ends after
//! BUDGET_MS of wall time; its samples' credit is kept (entropy.rs
//! `gather_part`) and the next part, at most every RETRY_MS, adds to it.
//! process.rs gathers only between requests, after the answer has gone:
//! the Open Runtime waits for at most one part, never for a whole gather.
//!
//! Pure: the core is behind `Cpu`, so tests/integration drives this file
//! against a model of core 0's scheduler (scenarios/corewait.rs).
use super::entropy;

/// The priority the service serves at (supervisor.c OPEN_EVENT_PRIORITY).
pub const SERVING: u32 = 150;
/// The priority it gathers at: the services' (prepare_process), where a
/// yield reaches Storage, Radio, USB Diagnostics and the supervisor.
pub const GATHERING: u32 = 100;
/// The least time between the starts of two parts.
pub const RETRY_MS: u64 = 5_000;
/// The most wall time one part takes (plus the one timeslice its last
/// yield can cost).
pub const BUDGET_MS: u64 = 200;

/// The core as the seed sees it.
pub trait Cpu {
    /// Set this thread's priority (transport.c set_own_priority): false if refused.
    fn set_priority(&mut self, priority: u32) -> bool;
    /// Give the core to another thread of this thread's priority (seL4_Yield).
    fn yield_now(&mut self);
    /// The timer's counter, low word.
    fn counter(&mut self) -> u32;
    fn now_ms(&mut self) -> u64;
}

/// The gather so far: when the last part began and the credit of all of them.
pub struct Seeder {
    tried_ms: Option<u64>,
    jitter: entropy::Jitter,
    /// Parts gathered (for the tests and the status line).
    pub gathers: u32,
}

impl Seeder {
    pub const fn new() -> Seeder {
        Seeder { tried_ms: None, jitter: entropy::Jitter::new(), gathers: 0 }
    }

    /// Bits credited so far, over every part.
    pub fn bits(&self) -> u32 {
        self.jitter.bits()
    }

    /// Gather one more part into `drbg` unless it is seeded already or the
    /// last part began under RETRY_MS ago. Whether it is seeded now.
    pub fn ensure(&mut self, drbg: &mut entropy::Drbg, cpu: &mut dyn Cpu) -> bool {
        if drbg.seeded() {
            return true;
        }
        let now = cpu.now_ms();
        if self.tried_ms.is_some_and(|t| now.wrapping_sub(t) < RETRY_MS) {
            return false;
        }
        self.tried_ms = Some(now);
        if !cpu.set_priority(GATHERING) {
            return false;
        }
        self.gathers = self.gathers.wrapping_add(1);
        let _ = entropy::gather_part(drbg, &mut self.jitter, &mut || {
            if cpu.now_ms().wrapping_sub(now) >= BUDGET_MS {
                return None;
            }
            cpu.yield_now();
            Some(cpu.counter())
        });
        cpu.set_priority(SERVING);
        drbg.seeded()
    }
}
