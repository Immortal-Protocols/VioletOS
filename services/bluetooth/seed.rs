//! The Bluetooth service's random generator seed (process.rs): timer jitter
//! across yields, gathered at the services' priority, never above it.
//!
//! The service serves the Open Runtime at 150 (supervisor.c
//! OPEN_EVENT_PRIORITY) on core 0, the core Storage, Radio, USB
//! Diagnostics, Runtime and the supervisor itself share at 100. A yield
//! there gives the core only to another thread of the same priority: a
//! gather of up to entropy.rs MAX_SAMPLES yields at 150 keeps every one of
//! them off the core for as long as it runs, and gathers no jitter from
//! them either. So the gather steps down to the services' priority, where
//! each yield lets them run, and comes back up; the supervisor gives the
//! service its own TCB for this (BT_SLOT_TCB, allowed up to 150). If it
//! cannot step down it does not gather: the generator stays unseeded and
//! pairing fails, rather than the core being held.
//!
//! A generator left unseeded is tried again from a request (a pairing's
//! keys), but at most once every RETRY_MS: never a gather inside every
//! request the Open Runtime waits on.
//!
//! Pure: the core is behind `Cpu`, so tests/integration drives this file
//! against a model of core 0's scheduler (scenarios/corewait.rs).
use super::entropy;

/// The priority the service serves at (supervisor.c OPEN_EVENT_PRIORITY).
pub const SERVING: u32 = 150;
/// The priority it gathers at: the services' (prepare_process), where a
/// yield reaches Storage, Radio, USB Diagnostics and the supervisor.
pub const GATHERING: u32 = 100;
/// The least time between two gathers.
pub const RETRY_MS: u64 = 5_000;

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

/// When the last gather was.
#[derive(Default)]
pub struct Seeder {
    tried_ms: Option<u64>,
    /// Gathers made (for the tests and the status line).
    pub gathers: u32,
}

impl Seeder {
    pub const fn new() -> Seeder {
        Seeder { tried_ms: None, gathers: 0 }
    }

    /// Seed `drbg` unless it is seeded already or the last try was under
    /// RETRY_MS ago. Whether it is seeded now.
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
        let _ = entropy::gather(drbg, &mut || {
            cpu.yield_now();
            cpu.counter()
        });
        cpu.set_priority(SERVING);
        drbg.seeded()
    }
}
