//! Calls to other services (`runtime/open/services.rs`): the table of what
//! the Open Runtime sends, and the rule over it. P5 of
//! docs/open-runtime-provable.md.
//!
//! The shipped file is included as it is. It names five neighbours through
//! `super::`, so `open` below stands where `runtime/open/mod.rs` stands on
//! the phone. Each neighbour is the shipped file too, or a module that holds
//! only the shipped file the rule reads:
//!
//! - `errno`: runtime/open/errno.rs, whole.
//! - `policy::wire`: system/sentinel/common.rs, the file policy.rs includes
//!   under that name. policy.rs itself is not built here.
//! - `gpu::proto`: services/gpu/proto.rs, as gpu.rs includes it.
//! - `memory::proto`: system/procmgr/proto.rs, as memory.rs includes it.
//!   It reads `super::{Layout, Message, Vma}` and `super::vma`, which
//!   memory.rs re-exports from the same two shipped files named here.
//!
//! What this build does not see: `#[cfg(fogona_vulkan)]` rows (five GPU
//! operations of the G Play image) and the `#[cfg(target_os = "none")]`
//! slot assert. On a host `may` also asserts that the operation is listed,
//! which the phone's build does not.

// A `#[path]` on an inline module sets the folder its children are read
// from. Each one below is runtime/open, so the paths inside read as they do
// in the shipped files.
#[path = "../../../runtime/open"]
pub mod open {
    #[path = "errno.rs"]
    pub mod errno;

    #[path = "."]
    pub mod policy {
        #[path = "../../system/sentinel/common.rs"]
        pub mod wire;
    }

    #[path = "."]
    pub mod gpu {
        #[path = "../../services/gpu/proto.rs"]
        pub mod proto;
    }

    #[path = "."]
    pub mod memory {
        pub use crate::protocol::Message;
        pub use crate::vma::{self, Layout, Vma};
        #[path = "../../system/procmgr/proto.rs"]
        pub mod proto;
    }

    #[path = "services.rs"]
    pub mod services;
}

pub use open::services::{admits, admits_question, allows, may, Op, Row, Service, Tier, TABLE, TIER};

/// The eight services, in the order of the enum.
pub const SERVICES: [Service; 8] =
    [Service::Runtime, Service::Display, Service::Procmgr, Service::Sentinel, Service::Gpu, Service::Files, Service::Net, Service::Bluetooth];

/// The three tiers.
pub const TIERS: [Tier; 3] = [Tier::Sys, Tier::App, Tier::Jit];

/// The specification of "listed": a plain scan of the table, written here
/// with field compares, apart from the shipped `listed` and `Op::same`.
pub fn scan(t: Tier, op: Op) -> bool {
    let mut i = 0;
    while i < TABLE.len() {
        let r = &TABLE[i];
        if r.op.service as u8 == op.service as u8 && r.op.code == op.code && r.op.sel == op.sel && r.tiers & (t as u8) != 0 {
            return true;
        }
        i += 1;
    }
    false
}

#[cfg(kani)]
mod proofs {
    use super::*;
    use crate::protocol::{Message, DENIED, OK, POLL};
    use open::errno;
    use open::services::refused;

    // The table has under 256 rows (tests/open_services.rs checks the count),
    // so 260 turns of a scan loop cover every row.
    const ROWS: u32 = 260;

    fn any_service() -> Service {
        let i: usize = kani::any();
        kani::assume(i < SERVICES.len());
        SERVICES[i]
    }
    fn any_tier() -> Tier {
        let i: usize = kani::any();
        kani::assume(i < TIERS.len());
        TIERS[i]
    }
    fn any_op() -> Op {
        Op { service: any_service(), code: kani::any(), sel: kani::any() }
    }

    // Bound: none on the inputs. Any tier, any of the eight services, any
    // u32 code and any u32 key, against every row of the host table (the
    // fogona_vulkan rows are not in it).
    // Covers: the rule as the file states it. The system tier may send
    // anything. Any other tier may send exactly what a plain scan finds.
    #[kani::proof]
    #[kani::unwind(260)]
    fn kani_services_allows_is_sys_or_scan() {
        let (t, op) = (any_tier(), any_op());
        let want = matches!(t, Tier::Sys) || scan(t, op);
        assert_eq!(allows(t, op), want);
    }

    // Bound: none on the inputs, as above.
    // Covers: P5 as the design words it, "a runtime sends only what the
    // table allows its tier": allows() equal to the scan for every tier.
    // KNOWN FAILURE: GAP: allows(Tier::Sys, op) is true for an operation with no row, so the table does not bound the system tier.
    #[kani::proof]
    #[kani::unwind(260)]
    fn kani_services_allows_agrees_with_scan() {
        let (t, op) = (any_tier(), any_op());
        assert_eq!(allows(t, op), scan(t, op));
    }

    // Bound: none on the inputs.
    // Covers: the contract's order of trust, whatever the operation: what
    // OPEN_JIT may send OPEN_APP may, and what OPEN_APP may the system may.
    #[kani::proof]
    #[kani::unwind(260)]
    fn kani_services_lower_tiers_are_allowed_a_subset() {
        let op = any_op();
        assert!(!allows(Tier::Jit, op) || allows(Tier::App, op));
        assert!(!allows(Tier::App, op) || allows(Tier::Sys, op));
        assert!(allows(Tier::Sys, op));
    }

    // Bound: none on the inputs. Covers: Runtime's endpoint and the
    // system's powers elsewhere (the pool at boot, the lock, the consent
    // store, the VPN, the volume's sectors) are the system runtime's alone.
    #[kani::proof]
    #[kani::unwind(260)]
    fn kani_services_only_the_system_reaches_runtime() {
        let (t, op) = (any_tier(), any_op());
        if matches!(op.service, Service::Runtime) && allows(t, op) {
            assert!(matches!(t, Tier::Sys));
        }
    }

    // Bound: any badge, op and key, for each of the eight services. Covers: a
    // service admits a request only from a runtime's badge, and then exactly
    // what that runtime's tier may send; each badge is one tier.
    // One service after another, and not a symbolic one: a service scans its
    // own rows, and a symbolic choice among eight row tables took the solver
    // over six minutes.
    #[kani::proof]
    #[kani::unwind(260)]
    fn kani_services_admits_by_badge_and_tier() {
        let badge: u32 = kani::any();
        let m = Message::new(kani::any(), kani::any(), kani::any());
        for s in SERVICES {
            match Tier::of_badge(s, badge) {
                None => assert!(!admits(s, badge, &m)),
                Some(t) => {
                    assert_eq!(admits(s, badge, &m), allows(t, Op::of(s, &m)));
                    match s {
                        Service::Runtime => assert!(badge == 9 && matches!(t, Tier::Sys)),
                        Service::Display => assert!(badge == 24 || badge == 32 || badge == 33),
                        _ => assert!(badge == 9 || badge == 10 || badge == 11),
                    }
                }
            }
        }
    }

    // Bound: none on the inputs. This is the host build of may(), which
    // asserts that the operation is listed. The harness calls it only for a
    // listed operation, so it shows a listed one gets a Permit. That an
    // unlisted one gets none (the assert fires) is in tests/open_services.rs.
    #[kani::proof]
    #[kani::unwind(260)]
    fn kani_services_may_grants_every_listed_operation() {
        let op = any_op();
        if scan(TIER, op) {
            assert!(may(op).is_some());
        }
    }

    // Bound: any two row numbers. Covers: no operation is listed twice.
    #[kani::proof]
    #[kani::unwind(2)]
    fn kani_services_no_row_is_duplicated() {
        let (i, j): (usize, usize) = (kani::any(), kani::any());
        kani::assume(i < TABLE.len() && j < TABLE.len() && i != j);
        let (a, b) = (&TABLE[i].op, &TABLE[j].op);
        assert!(!(a.service as u8 == b.service as u8 && a.code == b.code && a.sel == b.sel));
    }

    // Bound: any row number. Covers: a row names tiers and only tiers, the
    // system tier is among them, and a service that is not told apart by its
    // key has key 0 in its rows (so Op::of can produce the row).
    #[kani::proof]
    #[kani::unwind(2)]
    fn kani_services_every_row_is_well_formed() {
        let i: usize = kani::any();
        kani::assume(i < TABLE.len());
        let r = &TABLE[i];
        assert!(r.tiers != 0 && r.tiers & !7 == 0);
        assert!(r.tiers & Tier::Sys as u8 != 0);
        if !matches!(r.op.service, Service::Runtime | Service::Display | Service::Sentinel) {
            assert_eq!(r.op.sel, 0);
        }
        // A question to the Sentinel is a frame byte.
        if matches!(r.op.service, Service::Sentinel) && r.op.sel == 0 {
            assert!(r.op.code <= 0xff);
        }
    }

    // Bound: any two services. Covers: each service has its own slot, below
    // the first dynamic slot (64, pages.rs SLOT_DYNAMIC) and not the null
    // slot. That the numbers are supervisor.c's is in tests/open_services.rs.
    #[kani::proof]
    fn kani_services_slots_are_distinct_and_in_range() {
        let (a, b) = (any_service(), any_service());
        assert!(a.slot() >= 1 && a.slot() < 64);
        if a as u8 != b as u8 {
            assert!(a.slot() != b.slot());
        }
    }

    // Bound: any service and any message words. Covers: Op::of names a
    // request by its service, its op and, only where the service reads it,
    // its key. A POLL to Runtime is one operation whatever its key.
    #[kani::proof]
    fn kani_services_op_of_reads_what_the_service_reads() {
        let s = any_service();
        let m = Message::new(kani::any(), kani::any(), kani::any()).with_arg(kani::any());
        let op = Op::of(s, &m);
        assert!(op.service as u8 == s as u8 && op.code == m.op);
        let keyed = match s {
            Service::Runtime => m.op != POLL,
            Service::Display | Service::Sentinel => true,
            _ => false,
        };
        assert_eq!(op.sel, if keyed { m.key } else { 0 });
    }

    // Bound: any service. Covers: a refusal is never OK, and is the error
    // the service itself would give: EACCES from the four that answer with
    // an error number, DENIED from the rest.
    #[kani::proof]
    fn kani_services_refusal_is_an_error() {
        let s = any_service();
        let r = refused(s);
        assert!(r.op != OK && r.key == 0 && r.value == 0);
        let numbered = matches!(s, Service::Procmgr | Service::Files | Service::Net | Service::Bluetooth);
        assert_eq!(r.op, if numbered { errno::EACCES as u32 } else { DENIED });
    }
}
