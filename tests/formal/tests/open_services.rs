//! Plain tests of the shipped service table and rule
//! (`runtime/open/services.rs`), by enumeration. The Kani harnesses in
//! src/rules_services.rs cover the full u32 range of op and key. These cover
//! what Kani cannot reach on a host: `may` refusing by its assert, `call`
//! down to the IPC symbol, and the slot numbers against supervisor.c.
//!
//! The table here is the host build's: no `fogona_vulkan` rows.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::panic::catch_unwind;

use violetos_formal::protocol::{Message, EXECUTE, POLL};
use violetos_formal::rules_services::open::services::call;
use violetos_formal::rules_services::{allows, may, scan, Op, Service, Tier, SERVICES, TABLE, TIER, TIERS};

thread_local! {
    /// What reached the IPC symbol on this thread: the slot and the request.
    static SENT: RefCell<Vec<(u32, u32, u32)>> = const { RefCell::new(Vec::new()) };
}

/// The symbol under `Message::call` (runtime/protocol.rs). It records the
/// call and answers with op 0x5a5a so a test can tell an answer from a
/// refusal.
#[no_mangle]
extern "C" fn ipc_call(slot: u32, m: &mut Message) {
    SENT.with(|s| s.borrow_mut().push((slot, m.op, m.key)));
    m.op = 0x5a5a;
}

fn same(a: Op, b: Op) -> bool {
    a.service as u8 == b.service as u8 && a.code == b.code && a.sel == b.sel
}

/// Codes and keys worth asking about: every one in the table, its two
/// neighbours, the ends of u32 and the small numbers.
fn interesting() -> (Vec<u32>, Vec<u32>) {
    let mut codes: BTreeSet<u32> = (0..=0x200).collect();
    let mut sels: BTreeSet<u32> = (0..=0x40).collect();
    for r in TABLE {
        for d in [0u32, 1, u32::MAX] {
            codes.insert(r.op.code.wrapping_add(d));
            sels.insert(r.op.sel.wrapping_add(d));
        }
        // A key asked as a code and a code asked as a key.
        codes.insert(r.op.sel);
        sels.insert(r.op.code);
    }
    codes.insert(u32::MAX);
    sels.insert(u32::MAX);
    (codes.into_iter().collect(), sels.into_iter().collect())
}

#[test]
fn the_table_fits_the_unwind_bound_of_the_proofs() {
    // src/rules_services.rs unwinds its scans 260 times.
    assert!(!TABLE.is_empty() && TABLE.len() < 256, "{} rows", TABLE.len());
}

#[test]
fn no_row_is_duplicated() {
    for (i, a) in TABLE.iter().enumerate() {
        for (j, b) in TABLE.iter().enumerate() {
            assert!(i == j || !same(a.op, b.op), "rows {i} and {j}: service {} op {:#x} key {:#x}", a.op.service as u8, a.op.code, a.op.sel);
        }
    }
}

#[test]
fn every_service_has_a_row() {
    for s in SERVICES {
        assert!(TABLE.iter().any(|r| r.op.service as u8 == s as u8), "service {}", s as u8);
    }
}

/// The contract (docs/open-runtime-split.md): the system tier is in every
/// row, OPEN_JIT only where OPEN_APP is, and Runtime's rows are the system's.
#[test]
fn every_row_is_the_systems_and_the_others_follow_the_contract() {
    let (app, jit) = (Tier::App as u8, Tier::Jit as u8);
    for r in TABLE {
        assert!(r.tiers & Tier::Sys as u8 != 0);
        assert!(r.tiers & jit == 0 || r.tiers & app != 0);
        if matches!(r.op.service, Service::Runtime) {
            assert_eq!(r.tiers, Tier::Sys as u8);
        }
    }
    // Both lower tiers get something of every service but Runtime and (OPEN_JIT) Bluetooth.
    for s in SERVICES {
        let rows = |t: u8| TABLE.iter().filter(|r| r.op.service as u8 == s as u8 && r.tiers & t != 0).count();
        match s {
            Service::Runtime => assert_eq!(rows(app) + rows(jit), 0),
            Service::Bluetooth => assert!(rows(app) > 0 && rows(jit) == 0),
            _ => assert!(rows(app) > 0 && rows(jit) > 0, "service {}", s as u8),
        }
    }
}

/// allows() against the plain scan, for the two lower tiers, over every
/// interesting (service, op, key). For the system tier it is true for all.
#[test]
fn allows_is_the_scan_for_lower_tiers_and_true_for_sys() {
    let (codes, sels) = interesting();
    let mut asked = 0u64;
    for s in SERVICES {
        for &code in &codes {
            for &sel in &sels {
                let op = Op { service: s, code, sel };
                for t in [Tier::App, Tier::Jit] {
                    assert_eq!(allows(t, op), scan(t, op));
                }
                assert!(allows(Tier::Sys, op));
                asked += 1;
            }
        }
    }
    assert!(asked > 400_000, "{asked}");
}

/// A lower tier is allowed a subset of what the system tier is: over every
/// row, and over the rows with their tier bits read as any of the three.
#[test]
fn a_lower_tier_is_allowed_a_subset_of_sys() {
    for r in TABLE {
        for t in TIERS {
            if allows(t, r.op) {
                assert!(allows(Tier::Sys, r.op) && scan(Tier::Sys, r.op));
            }
        }
        assert!(r.tiers & Tier::Sys as u8 != 0, "a row the system tier is not in");
    }
}

/// The rule as P5 words it would have allows() equal to the scan for the
/// system tier too. It is not: an operation with no row is allowed.
// KNOWN FAILURE: GAP: allows(Tier::Sys, op) is true for an operation with no row (Gpu, op 0xffff, key 0).
#[test]
#[should_panic(expected = "the table does not bound the system tier")]
fn allows_agrees_with_the_scan_for_the_system_tier() {
    let op = Op { service: Service::Gpu, code: 0xffff, sel: 0 };
    assert!(!scan(Tier::Sys, op), "the counterexample got a row: pick another");
    assert_eq!(allows(Tier::Sys, op), scan(Tier::Sys, op), "the table does not bound the system tier");
}

/// may() on a host: a Permit for each row, and for a (service, op, key)
/// with no row for this tier the assert fires, so no Permit comes back.
#[test]
fn may_grants_a_permit_only_for_a_row_of_this_tier() {
    assert!(matches!(TIER, Tier::Sys));
    for r in TABLE {
        assert!(may(r.op).is_some());
    }
    let (codes, sels) = interesting();
    let mut refused = 0;
    'all: for s in SERVICES {
        // A few hundred unlisted operations per service: every table code
        // of the service with a key it is not listed under, and the reverse.
        for &code in codes.iter().filter(|c| **c >= 0x1f0 || TABLE.iter().any(|r| r.op.code == **c)) {
            for &sel in sels.iter().step_by(7) {
                let op = Op { service: s, code, sel };
                if scan(TIER, op) {
                    continue;
                }
                let got = catch_unwind(|| may(op).is_some());
                assert!(got.is_err(), "service {} op {code:#x} key {sel:#x}: no row, and may() answered {got:?}", s as u8);
                refused += 1;
                if refused % 400 == 0 {
                    continue 'all;
                }
            }
        }
    }
    assert!(refused >= 8 * 400 - 400, "{refused}");
}

/// call(): each row's request reaches the IPC symbol once, on the slot of
/// its own service, unchanged, and the answer comes back.
#[test]
fn call_sends_a_listed_request_once_to_its_services_slot() {
    for r in TABLE {
        let s = r.op.service;
        // The message Op::of reads this row from.
        let m = Message::new(r.op.code, r.op.sel, 7);
        let named = Op::of(s, &m);
        assert!(same(named, r.op));
        SENT.with(|x| x.borrow_mut().clear());
        let answer = call(s, m);
        let sent = SENT.with(|x| x.borrow().clone());
        assert_eq!(sent, vec![(s.slot(), r.op.code, r.op.sel)]);
        assert_eq!(answer.op, 0x5a5a);
    }
}

/// call(): a request with no row sends nothing. On a host it stops at the
/// assert in may().
#[test]
fn call_sends_nothing_for_an_unlisted_request() {
    for s in SERVICES {
        let m = Message::new(0x7fff_0000, 0x7fff_0001, 0);
        assert!(!scan(TIER, Op::of(s, &m)));
        SENT.with(|x| x.borrow_mut().clear());
        assert!(catch_unwind(|| call(s, m).op).is_err());
        assert!(SENT.with(|x| x.borrow().is_empty()));
    }
}

/// A POLL to Runtime is one operation whatever its key, and is listed.
#[test]
fn a_poll_is_listed_under_any_key() {
    for key in [0, 1, 0x40, u32::MAX] {
        let op = Op::of(Service::Runtime, &Message::new(POLL, key, 3));
        assert!(op.sel == 0 && scan(TIER, op));
    }
}

/// A Sentinel question is a row by its frame byte with key 0. So a message
/// to the Sentinel whose op is that byte and whose key is 0 is also named by
/// that row. The table does not tell the two apart. Recorded, not a fault:
/// policy.rs sends only EXECUTE with REQ_MAGIC.
#[test]
fn a_sentinel_question_row_also_names_a_bare_message() {
    let ask = TABLE.iter().find(|r| matches!(r.op.service, Service::Sentinel) && r.op.sel == 0).unwrap();
    assert!(ask.op.code != EXECUTE);
    let bare = Message::new(ask.op.code, 0, 0);
    assert!(scan(TIER, Op::of(Service::Sentinel, &bare)));
}

/// The number after `name =` in supervisor.c.
fn c_enum(text: &str, name: &str) -> u32 {
    let mut found = Vec::new();
    for (at, _) in text.match_indices(name) {
        let before = text[..at].chars().next_back().unwrap_or(' ');
        let rest = &text[at + name.len()..];
        if before.is_alphanumeric() || before == '_' || !rest.trim_start().starts_with('=') {
            continue;
        }
        let digits: String = rest.trim_start()[1..].trim_start().chars().take_while(|c| c.is_ascii_digit()).collect();
        found.push(digits.parse::<u32>().unwrap_or_else(|_| panic!("{name} is not a plain number")));
    }
    assert_eq!(found.len(), 1, "{name}: {found:?}");
    found[0]
}

/// Each service's slot is the supervisor's OPEN_SLOT_* for it, the slots
/// are distinct, in range, and none is a slot the supervisor fills with
/// something that is not that service.
#[test]
fn slots_are_the_supervisors() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../system/supervisor/supervisor.c");
    let c = std::fs::read_to_string(path).unwrap();
    let names = [
        (Service::Runtime, "OPEN_SLOT_RUNTIME"),
        (Service::Display, "OPEN_SLOT_DISPLAY"),
        (Service::Procmgr, "OPEN_SLOT_PROCMGR"),
        (Service::Sentinel, "OPEN_SLOT_SENTINEL"),
        (Service::Gpu, "OPEN_SLOT_GPU"),
        (Service::Files, "OPEN_SLOT_FILES"),
        (Service::Net, "OPEN_SLOT_NET"),
        (Service::Bluetooth, "OPEN_SLOT_BT"),
    ];
    assert_eq!(names.len(), SERVICES.len());
    let mut seen = BTreeSet::new();
    for (s, name) in names {
        assert_eq!(s.slot(), c_enum(&c, name), "{name}");
        // Below the first dynamic slot (64) and not the null slot.
        assert!((1..64).contains(&s.slot()));
        assert!(seen.insert(s.slot()), "{name} shares a slot");
    }
    // The Open Runtime's other fixed slots.
    for other in [
        "OPEN_SLOT_CNODE",
        "OPEN_SLOT_PD",
        "OPEN_SLOT_ASID",
        "OPEN_SLOT_KERNEL",
        "OPEN_SLOT_AUTHORITY",
        "OPEN_SLOT_FAULT_EP",
        "OPEN_SLOT_TIMER",
        "OPEN_SLOT_WAKE",
        "OPEN_SLOT_SCHED_CONTROL",
        "OPEN_SLOT_SCHED_CORES",
        "OPEN_SLOT_POOL",
        "OPEN_SLOT_HOTSWAP",
    ] {
        assert!(!seen.contains(&c_enum(&c, other)), "{other} is a service's slot");
    }
}
