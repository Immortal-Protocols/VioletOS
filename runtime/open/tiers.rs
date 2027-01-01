// The runtimes' tiers, the services they call and the badges that tell the
// runtimes apart: the part of the badge contract (services.rs) that needs
// nothing else. services.rs includes it (`include!`); a service with no heap,
// Display, includes it as a module of its own. No state, no kernel calls.

/// What a runtime is trusted with. One bit each: a row of `TABLE` names a set.
/// Bit 8 is kept for OPEN_AGENT, should the Agent get a runtime of its own
/// (docs/open-runtime-split.md, Decision 5): no row names it yet.
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Tier {
    Sys = 1,
    App = 2,
    Jit = 4,
}

/// The badges the supervisor gives each runtime's endpoint capabilities
/// (supervisor.c OPEN_RUNTIME_BADGE is the system's). On Display the
/// runtime's component number is its badge, so there the others are new
/// numbers above every component's. 12 and 34 are kept for OPEN_AGENT.
pub const BADGE_SYS: u32 = 9;
pub const BADGE_APP: u32 = 10;
pub const BADGE_JIT: u32 = 11;
pub const DISPLAY_BADGE_SYS: u32 = 24;
pub const DISPLAY_BADGE_APP: u32 = 32;
pub const DISPLAY_BADGE_JIT: u32 = 33;

impl Tier {
    /// The runtime that holds `badge` on `s`'s endpoint, if a runtime does.
    /// On Runtime's endpoint 10 to 14 are the older catalog apps' badges, so
    /// there only the system runtime has one.
    pub const fn of_badge(s: Service, badge: u32) -> Option<Tier> {
        match (s, badge) {
            (Service::Runtime, BADGE_SYS) => Some(Tier::Sys),
            (Service::Runtime, _) => None,
            (Service::Display, DISPLAY_BADGE_SYS) => Some(Tier::Sys),
            (Service::Display, DISPLAY_BADGE_APP) => Some(Tier::App),
            (Service::Display, DISPLAY_BADGE_JIT) => Some(Tier::Jit),
            (Service::Display, _) => None,
            (_, BADGE_SYS) => Some(Tier::Sys),
            (_, BADGE_APP) => Some(Tier::App),
            (_, BADGE_JIT) => Some(Tier::Jit),
            _ => None,
        }
    }
}
/// The processes the runtime calls.
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Service {
    /// Runtime, the broker: power, sound, radio, Storage's lane.
    Runtime,
    Display,
    /// The process manager: every app's memory.
    Procmgr,
    Sentinel,
    Gpu,
    /// The file bridge: /data (AArch64).
    Files,
    /// The net bridge: sockets (AArch64).
    Net,
    /// The Bluetooth service (AArch64).
    Bluetooth,
}
impl Service {
    /// The endpoint's slot in this process's CSpace (supervisor.c OPEN_SLOT_*).
    pub const fn slot(self) -> u32 {
        match self {
            Service::Runtime => 2,
            Service::Display => 14,
            Service::Procmgr => 18,
            Service::Sentinel => 9,
            Service::Gpu => 28,
            Service::Files => 27,
            Service::Net => 17,
            Service::Bluetooth => 19,
        }
    }
}
