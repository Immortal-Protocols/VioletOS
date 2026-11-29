//! Waiting on core 0, where the Open Runtime and the services it calls run
//! at 150 (supervisor.c OPEN_EVENT_PRIORITY) above Storage, Radio, USB
//! Diagnostics, Runtime and the supervisor at 100. The handset (claude/
//! gaps3-bt, November 29, 2026) stopped answering USB for an hour after
//! request 0x6c timed out, while the Open Runtime's loop, through Display,
//! kept Touch kicking the SoC watchdog.
//!
//! - The Bluetooth service's seed (services/bluetooth/seed.rs) against a
//!   model of the kernel's fixed-priority scheduler: a yield reaches only
//!   threads of the yielder's priority, so a gather at 150 held the whole
//!   priority-100 tier off the core (and gathered no jitter from it), at
//!   start and again inside a request whenever the generator was unseeded.
//! - The watchdog's gate (platform/sel4/include/watchdog_gate.h) against a
//!   model of the watchdog chain: with the supervisor's loop stopped, the
//!   chain alone kept the phone from resetting; the supervisor's heartbeat
//!   gate turns that into a reset.
use crate::btservice::seed::{self, Cpu, Seeder};
use crate::open::entropy::{self, Drbg};

/// Core 0 as the kernel schedules it (MCS, fixed priorities, round robin
/// within one): the thread under test yields at `priority`; each other
/// thread that is ready at that priority or above then runs one turn (one
/// above it would have preempted already), one below it does not run.
struct Core0 {
    now_ns: u64,
    priority: u32,
    refuse: bool,
    others: Vec<Other>,
    lcg: u64,
    /// Yields made, by the priority they were made at.
    yields: std::collections::BTreeMap<u32, u32>,
}
struct Other {
    name: &'static str,
    priority: u32,
    /// Always ready (a service with work queued, USB Diagnostics' spin
    /// after traffic), else ready with `pending` turns of work.
    busy: bool,
    pending: u32,
    turns: u32,
    /// When its last pending turn ran.
    done_ns: Option<u64>,
}
/// A seL4_Yield's cost; and a turn's, between these.
const YIELD_NS: u64 = 300;
const TURN_NS: (u64, u64) = (20_000, 120_000);

impl Core0 {
    fn new(others: Vec<Other>) -> Core0 {
        Core0 { now_ns: 1_000_000_000, priority: seed::SERVING, refuse: false, others, lcg: 0x2545_f491, yields: Default::default() }
    }
    fn other(&self, name: &str) -> &Other {
        self.others.iter().find(|o| o.name == name).unwrap()
    }
    fn at(&self, priority: u32) -> u32 {
        self.yields.get(&priority).copied().unwrap_or(0)
    }
}
fn service(name: &'static str, pending: u32) -> Other {
    Other { name, priority: 100, busy: false, pending, turns: 0, done_ns: None }
}
fn busy(name: &'static str) -> Other {
    Other { name, priority: 100, busy: true, pending: 0, turns: 0, done_ns: None }
}
impl Cpu for Core0 {
    fn set_priority(&mut self, priority: u32) -> bool {
        if self.refuse {
            return false;
        }
        self.priority = priority;
        true
    }
    fn yield_now(&mut self) {
        *self.yields.entry(self.priority).or_default() += 1;
        self.now_ns += YIELD_NS;
        for i in 0..self.others.len() {
            let o = &self.others[i];
            if o.priority < self.priority || !(o.busy || o.pending > 0) {
                continue;
            }
            self.lcg = self.lcg.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            self.now_ns += TURN_NS.0 + (self.lcg >> 33) % (TURN_NS.1 - TURN_NS.0);
            let now = self.now_ns;
            let o = &mut self.others[i];
            o.turns += 1;
            if o.pending > 0 {
                o.pending -= 1;
                if o.pending == 0 {
                    o.done_ns = Some(now);
                }
            }
        }
    }
    fn counter(&mut self) -> u32 {
        // The handset's generic timer: 13 MHz.
        (self.now_ns * 13 / 1000) as u32
    }
    fn now_ms(&mut self) -> u64 {
        self.now_ns / 1_000_000
    }
}

fn drbg() -> Drbg {
    Drbg::new(crate::open::sha256)
}

#[test]
fn the_bluetooth_seed_lets_the_services_on_its_core_run_and_gathers_their_jitter() {
    // At start: USB Diagnostics has the host's 0x6c to pass on, the
    // supervisor to answer it, Storage a request, Runtime's lane work queued.
    let mut core = Core0::new(vec![service("usb-diagnostics", 3), service("supervisor", 1), service("storage", 2), busy("runtime-lane")]);
    let start = core.now_ns;
    let mut d = drbg();
    let mut s = Seeder::new();
    assert!(s.ensure(&mut d, &mut core), "seeded from the services' timing");
    // Every yield at the services' priority, none at the one it serves at.
    assert_eq!(core.at(seed::SERVING), 0, "a yield at 150 reaches none of the services on core 0");
    assert!(core.at(seed::GATHERING) > 0);
    assert_eq!(core.priority, seed::SERVING, "back at its own priority to serve");
    // The services' work was done while it gathered, within a few of its
    // yields, not after it: the host's request is answered in time (moto_package.c: 3 s).
    for name in ["usb-diagnostics", "supervisor", "storage"] {
        let done = core.other(name).done_ns.unwrap_or_else(|| panic!("{name} never ran during the seed"));
        assert!(done - start < 1_000_000, "{name} waited {} us for the seed", (done - start) / 1000);
    }
    assert!(core.other("runtime-lane").turns > 0);
    // Seeded: no further gather, not even from a request.
    let yields = core.at(seed::GATHERING);
    let mut out = [0u8; 16];
    assert!(s.ensure(&mut d, &mut core) && d.fill(&mut out));
    assert_eq!(core.at(seed::GATHERING), yields);
    assert_eq!(s.gathers, 1);
    // The shipped process seeds through seed.rs, nowhere else.
    let process = std::fs::read_to_string("services/bluetooth/process.rs").unwrap();
    assert!(!process.contains("entropy::gather"), "process.rs gathers only through seed.rs");
    assert!(process.contains("(*core::ptr::addr_of_mut!(SEEDER)).ensure(drbg(), &mut Core)"));
    let sup = std::fs::read_to_string("system/supervisor/supervisor.c").unwrap();
    assert!(sup.contains("check(seL4_TCB_SetMCPriority(procs[BT].task.thread, seL4_CapInitThreadTCB, OPEN_EVENT_PRIORITY));"));
    assert!(sup.contains("check(seL4_CNode_Copy(procs[BT].task.caps, BT_SLOT_TCB, CAP_BITS, seL4_CapInitThreadCNode,"));
}

#[test]
fn an_unseeded_bluetooth_service_never_gathers_inside_every_request() {
    // Nothing else to run: every yield returns at once, a constant step,
    // which entropy.rs credits with nothing. The generator stays unseeded.
    let mut core = Core0::new(vec![]);
    let mut d = drbg();
    let mut s = Seeder::new();
    assert!(!s.ensure(&mut d, &mut core));
    let first = core.at(seed::GATHERING);
    assert_eq!(first, entropy::MAX_SAMPLES, "one bounded gather");
    assert_eq!(core.at(seed::SERVING), 0);
    // The host asks for random bytes on every pass the Open Runtime ticks
    // (runtime/open/bluetooth.rs `poll`): 16 ms apart for a few seconds.
    // Each is refused at once; no gather holds the request the Open Runtime waits in.
    for _ in 0..(seed::RETRY_MS / 16 - 1) {
        core.now_ns += 16_000_000;
        assert!(!s.ensure(&mut d, &mut core));
    }
    assert_eq!(core.at(seed::GATHERING), first, "no gather within RETRY_MS");
    // Then one more try, below the services again.
    core.now_ns += 32_000_000;
    assert!(!s.ensure(&mut d, &mut core));
    assert_eq!((core.at(seed::GATHERING), core.at(seed::SERVING), s.gathers), (2 * first, 0, 2));
}

#[test]
fn a_bluetooth_service_that_cannot_step_down_does_not_gather_at_150() {
    let mut core = Core0::new(vec![service("usb-diagnostics", 3)]);
    core.refuse = true;
    let mut d = drbg();
    assert!(!Seeder::new().ensure(&mut d, &mut core));
    assert!(core.yields.is_empty(), "no yield at all: {:?}", core.yields);
    assert!(!d.seeded());
}

// ---- The watchdog chain ----

#[repr(C)]
#[derive(Default)]
struct Gate {
    seen: u32,
    since: u32,
}
extern "C" {
    fn violet_watchdog_gate_open(g: *mut Gate, beat: u32, now: u32, limit: u32) -> i32;
    fn violet_watchdog_gate_ms() -> u32;
}

/// What the supervisor's loop is doing at a time (ms).
#[derive(Clone, Copy, PartialEq)]
enum Sup {
    /// Its health tick every 100 ms (500 ms while frozen to idle).
    Running { tick_ms: u64 },
    /// Stopped: blocked in a call that never returns, parked in stop(), or
    /// kept off core 0.
    Stopped,
    /// Suspended to RAM: nothing runs; it kicks the watchdog itself after.
    Asleep,
}

/// The handset's chain, in 10 ms steps: the supervisor counts its
/// heartbeat (supervisor.c TOUCH_HEARTBEAT); the Open Runtime's loop asks
/// Display, which asks Touch, every 500 ms (runtime/open/mod.rs
/// `liveness`); Touch kicks TOPRGU at most every 100 ms (watchdog.c),
/// through the gate when `gated`; TOPRGU resets the phone 15 s after its
/// last kick (LK's setting). USB Diagnostics hands request 0x6c to the
/// supervisor at `usb_ms` and waits for its answer. Returns when the phone
/// reset (ms), if it did, and whether 0x6c was answered.
fn chain(total_ms: u64, sup: &dyn Fn(u64) -> Sup, gated: bool, usb_ms: u64) -> (Option<u64>, bool) {
    const TICKS_PER_MS: u32 = 13_000;
    let ticks = |ms: u64| (ms * TICKS_PER_MS as u64) as u32; // the 32-bit counter, wrapping
    let limit = unsafe { violet_watchdog_gate_ms() } * TICKS_PER_MS;
    let (mut gate, mut beat) = (Gate::default(), 0u32);
    let (mut last_kick, mut last_reload, mut answered) = (0u64, 0u32, false);
    let mut last_tick = 0u64;
    let mut was_asleep = false;
    for ms in (0..total_ms).step_by(10) {
        let state = sup(ms);
        match state {
            Sup::Running { tick_ms } => {
                if was_asleep {
                    // suspend.h: put back as it was, and kicked.
                    last_kick = ms;
                    was_asleep = false;
                }
                if ms - last_tick >= tick_ms {
                    last_tick = ms;
                    beat = beat.wrapping_add(1).max(1);
                }
                if ms >= usb_ms {
                    answered = true;
                }
            }
            Sup::Asleep => {
                was_asleep = true;
                // The sleep's own watchdog (31 s, suspend.h) covers it.
                last_kick = ms;
                continue;
            }
            Sup::Stopped => {}
        }
        if ms % 500 == 0 {
            // Touch serves the sample: watchdog_progress.
            let now = ticks(ms);
            let open = !gated || unsafe { violet_watchdog_gate_open(&mut gate, beat, now, limit) } != 0;
            if open && now.wrapping_sub(last_reload) >= 100 * TICKS_PER_MS {
                last_reload = now;
                last_kick = ms;
            }
        }
        if ms - last_kick > 15_000 {
            return (Some(ms), answered);
        }
    }
    (None, answered)
}

#[test]
fn a_stopped_supervisor_loop_ends_in_a_reset_not_an_hour_of_silence() {
    // As on the phone: healthy for 40 s after start (Home shown, the
    // Wi-Fi profile sent), then the loop stops; the host's 0x6c at 45 s.
    let sup = |ms: u64| if ms < 40_000 { Sup::Running { tick_ms: 100 } } else { Sup::Stopped };
    let hour = 3_600_000;
    // Before: the chain alone kept the watchdog fed. An hour later the
    // phone had neither answered nor reset.
    assert_eq!(chain(hour, &sup, false, 45_000), (None, false));
    // Now: Touch stops kicking once the heartbeat has not moved for
    // WATCHDOG_GATE_MS, and the watchdog resets the phone.
    let gate = unsafe { violet_watchdog_gate_ms() } as u64;
    let (reset, answered) = chain(hour, &sup, true, 45_000);
    let reset = reset.expect("the phone resets");
    assert!(!answered);
    assert!(reset > 40_000 + gate && reset <= 40_000 + gate + 15_000 + 600, "reset at {reset} ms");
}

#[test]
fn a_healthy_supervisor_is_never_reset_by_its_gate() {
    let gate = unsafe { violet_watchdog_gate_ms() } as u64;
    // Two hours (the 13 MHz counter wraps every 330 s): frozen to idle for
    // ten minutes (its tick every 500 ms), a slow call of its own (an
    // update's digest, a catalog commit) of 20 s, a minute asleep in RAM.
    let sup = move |ms: u64| match ms {
        600_000..=1_200_000 => Sup::Running { tick_ms: 500 },
        2_000_000..=2_020_000 => Sup::Stopped,
        3_000_000..=3_060_000 => Sup::Asleep,
        _ => Sup::Running { tick_ms: 100 },
    };
    assert!(gate > 20_000);
    assert_eq!(chain(7_200_000, &sup, true, 0), (None, true));
    // A supervisor that never counted (its boot, an older image) is kicked as before.
    assert_eq!(chain(600_000, &|_| Sup::Stopped, true, 0), (None, false));
}
