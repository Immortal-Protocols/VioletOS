//! Plain tests for G1 over the shipped gates of runtime/open/channels.rs
//! (included by `#[path]` in src/rules_channels.rs, not copied).
//!
//! They say the same two things as the Kani harnesses there, by counting
//! through the inputs, and they hold each fault as a concrete case:
//! 1. the rule of each gate as the code has it, over every port and every
//!    `serves` byte, with real owner names;
//! 2. the property the design wants, that no gate lets a public app reach
//!    another owner's app without consent. Where the code does not have it
//!    the test is `#[should_panic]` and marked KNOWN FAILURE.
//!
//! The gates with no rule (`_unchecked`) have no test of the second kind
//! here. Three of them see one app only, so no test on them can tell a
//! right body from a wrong one. The fourth, exec_inherit_unchecked, has
//! its statement as a Kani harness in src/rules_channels.rs.

use violetos_formal::rules_channels::channels::{self, Channel, Party, Permit};
use violetos_formal::rules_channels::loopback::{self, AGENT_PORT, SERVE_APPS, SERVE_LADYBIRD};
use violetos_formal::rules_channels::signal::{self, Child, SIGCHLD};
use violetos_formal::rules_channels::world::{Process, World, N};

/// Owner names, the empty one among them (an app that is not there), and
/// two that differ only in length or in the last byte.
const OWNERS: [&str; 6] = ["", "notes", "note", "notez", "ladybird", "a-name-longer-than-four-bytes"];

fn party(owner: &str, pid: u32) -> Party<'_> {
    Party { owner, pid }
}

// ---- the rule of each gate, as the code has it ----

/// Every port, every `serves` byte, both `ladybird` values, same owner and
/// not: 134 million calls of the shipped gate.
#[test]
fn loopback_stream_rule_for_every_port_and_serves_byte() {
    for (from, to) in [("notes", "notes"), ("notes", "music"), ("", ""), ("", "music")] {
        let same = from == to;
        for serves in 0..=u8::MAX {
            let declared_apps = serves & SERVE_APPS != 0;
            for ladybird in [false, true] {
                let declared = declared_apps || (ladybird && serves & SERVE_LADYBIRD != 0);
                for port in 0..=u16::MAX {
                    let permit = channels::loopback_stream(party(from, 7), party(to, 8), serves, port, ladybird).is_some();
                    assert_eq!(permit, port != AGENT_PORT && (same || declared), "{from} {to} {serves} {port} {ladybird}");
                    assert_eq!(permit, loopback::may_reach_tcp(same, serves, port, ladybird));
                }
            }
        }
    }
}

/// Every pair of the owner names: equality of owners is equality of the
/// whole name, and nothing else of a Party is read.
#[test]
fn loopback_gates_compare_whole_owner_names() {
    for from in OWNERS {
        for to in OWNERS {
            for serves in 0..=u8::MAX {
                for (p, q) in [(0, 0), (7, 7), (7, 8), (u32::MAX, 1)] {
                    let datagram = channels::loopback_datagram(party(from, p), party(to, q), serves).is_some();
                    assert_eq!(datagram, from == to || serves & SERVE_APPS != 0, "{from} {to} {serves}");
                    for ladybird in [false, true] {
                        let stream = channels::loopback_stream(party(from, p), party(to, q), serves, 8080, ladybird).is_some();
                        assert_eq!(stream, from == to || serves & SERVE_APPS != 0 || (ladybird && serves & SERVE_LADYBIRD != 0), "{from} {to} {serves} {ladybird}");
                        // G1: across owners only as the receiver's manifest says.
                        if stream && from != to {
                            assert!(serves & (SERVE_APPS | SERVE_LADYBIRD) != 0);
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn agent_model_rule_is_the_listeners_identity_alone() {
    for from in OWNERS {
        for to in OWNERS {
            for agent in [false, true] {
                assert_eq!(channels::agent_model(party(from, 5), party(to, 2), agent).is_some(), agent, "{from} {to}");
            }
        }
    }
}

/// Every sender and target pid in 0..6 and every ancestry of up to 3 pids
/// from 0..6.
#[test]
fn signal_rule_is_self_or_ancestor() {
    let mut chains: Vec<Vec<u32>> = vec![vec![]];
    for a in 0..6 {
        chains.push(vec![a]);
        for b in 0..6 {
            chains.push(vec![a, b]);
            for c in 0..6 {
                chains.push(vec![a, b, c]);
            }
        }
    }
    for from in 0..6u32 {
        for to in 0..6u32 {
            for chain in &chains {
                let permit = channels::signal(from, to, chain).is_some();
                assert_eq!(permit, to == from || chain.iter().any(|&p| p == from), "{from} {to} {chain:?}");
                assert_eq!(permit, signal::may_signal(from, to, chain));
            }
        }
    }
}

/// Every list of up to 3 children with pids from 4..7, ended or not, and
/// wait4 arguments on both sides of every case.
#[test]
fn child_status_rule_is_a_named_ended_child_of_the_list() {
    let one: Vec<Child> = (4..7u32).flat_map(|pid| [None, Some(0x100)].map(|status| Child { pid, status, exit_signal: SIGCHLD })).collect();
    let mut lists: Vec<Vec<Child>> = vec![vec![]];
    for a in &one {
        lists.push(vec![*a]);
        for b in &one {
            lists.push(vec![*a, *b]);
            for c in &one {
                lists.push(vec![*a, *b, *c]);
            }
        }
    }
    let me = 3u32;
    for children in &lists {
        for pid in [i32::MIN, -7, -3, -2, -1, 0, 1, 3, 4, 5, 6, 7, i32::MAX] {
            let named = |c: &Child| pid == -1 || pid == 0 || (pid > 0 && c.pid == pid as u32) || (pid < -1 && pid.unsigned_abs() == me);
            let first = children.iter().position(|c| named(c) && c.status.is_some());
            let got = channels::child_status(party("notes", me), children, pid).map(|k| k.map(|(k, _)| k));
            match got {
                Ok(Some(k)) => assert_eq!(Some(k), first, "{children:?} {pid}"),
                Ok(None) => assert!(first.is_none() && children.iter().any(named), "{children:?} {pid}"),
                Err(()) => assert!(!children.iter().any(named), "{children:?} {pid}"),
            }
            assert_eq!(got, signal::wait_pick(children, pid, me));
        }
    }
}

const CHANNELS: [Channel; 22] = [
    Channel::TmpCommons,
    Channel::TmpReserved,
    Channel::DataShared,
    Channel::ProgramFiles,
    Channel::SharedMapping,
    Channel::LoopbackStream,
    Channel::LoopbackDatagram,
    Channel::AgentModel,
    Channel::PassedDescriptor,
    Channel::ExecInherit,
    Channel::Signal,
    Channel::ChildStatus,
    Channel::Settings,
    Channel::Notice,
    Channel::TopEdge,
    Channel::AppApi,
    Channel::UiTree,
    Channel::Screen,
    Channel::Gesture,
    Channel::Open,
    Channel::AppFacts,
    Channel::Lifecycle,
];

/// The answer gates add nothing: yes is a Permit, no is the same no.
#[test]
fn file_and_command_pass_the_answer_through() {
    assert!(channels::file(Ok(())).is_ok());
    for errno in (-200..=200).chain([i32::MIN, i32::MAX]) {
        assert_eq!(channels::file(Err(errno)), Err(errno));
    }
    for (k, ch) in CHANNELS.into_iter().enumerate() {
        // The list is the whole enum, in its order.
        assert_eq!(ch as u8 as usize, k);
        assert!(channels::command(ch, Ok(())).is_ok());
        assert_eq!(channels::command(ch, Err("error not allowed\n")), Err("error not allowed\n"));
    }
}

/// A Permit carries nothing: not the channel, not the two apps.
#[test]
fn a_permit_has_no_size() {
    assert_eq!(std::mem::size_of::<Permit>(), 0);
}

// ---- the property the design wants: the process gates ----

fn process(pid: u32, ppid: u32, owner: u32, core: bool) -> Process {
    Process { pid, ppid, owner, core, ended: None }
}

/// Every table of 4 processes with pids 1 to 4, parents from 0..=5 (5: a
/// process that has ended), two owners and every core flag, that fork and
/// execve can leave (world `as_fork_and_exec_leave_it`, assumed).
fn worlds(mut each: impl FnMut(&World)) -> u32 {
    let mut count = 0;
    for parents in 0..6u32.pow(N as u32) {
        for bits in 0..1u32 << (3 * N) {
            let mut table = [process(0, 0, 0, false); N];
            for (k, p) in table.iter_mut().enumerate() {
                let ppid = parents / 6u32.pow(k as u32) % 6;
                let b = bits >> (3 * k);
                *p = Process { pid: k as u32 + 1, ppid, owner: b & 1, core: b & 2 != 0, ended: (b & 4 != 0).then_some(0x100) };
            }
            let w = World { table };
            if w.well_formed() && w.as_fork_and_exec_leave_it() {
                count += 1;
                each(&w);
            }
        }
    }
    count
}

/// A public app's kill, and the wait status it takes, stay in its own app.
/// Owners come from `World`, a model of fork and exec written in
/// src/rules_channels.rs, under its assumed rule. The shipped gates
/// `signal` and `child_status` take only pids.
#[test]
fn a_public_app_signals_and_waits_inside_its_own_app() {
    let mut crossings_by_core = 0;
    let count = worlds(|w| {
        for from in 0..N {
            for to in 0..N {
                if w.kill(from, to).is_some() && w.table[from].owner != w.table[to].owner {
                    assert!(w.table[from].core, "{w:?} {from} {to}");
                    crossings_by_core += 1;
                }
            }
            for pid in [-1, 0, 1, 2, 3, 4] {
                if let Some(child) = w.wait(from, pid) {
                    assert_eq!(w.table[child].ppid, w.table[from].pid);
                    if w.table[child].owner != w.table[from].owner {
                        assert!(w.table[from].core, "{w:?} {from} {pid}");
                    }
                }
            }
        }
    });
    // The assumption leaves worlds to look at, and core apps do cross.
    assert!(count > 10_000, "{count}");
    assert!(crossings_by_core > 0);
}

/// Home (pid 2, core) forked pid 5, which started the Notes program by
/// execve and so became the app notes (manifest.rs `exec_identity`).
fn home_started_notes() -> World {
    const HOME: u32 = 0;
    const NOTES: u32 = 1;
    World { table: [process(2, 0, HOME, true), Process { ended: Some(9), ..process(5, 2, NOTES, false) }, process(6, 5, NOTES, false), process(7, 0, 2, false)] }
}

// Owners come from `World`, a model of fork and exec written in
// src/rules_channels.rs. The shipped gate `signal` takes only pids.
// KNOWN FAILURE: GAP: kill is pid ancestry only, so a core app's kill reaches the other app its child became.
#[test]
#[should_panic(expected = "kill crossed owners")]
fn kill_never_crosses_owners() {
    let w = home_started_notes();
    for from in 0..N {
        for to in 0..N {
            if w.kill(from, to).is_some() {
                assert!(w.table[from].owner == w.table[to].owner, "kill crossed owners: pid {} to pid {}", w.table[from].pid, w.table[to].pid);
            }
        }
    }
}

// Owners come from `World`, a model of fork and exec written in
// src/rules_channels.rs. The shipped gate `child_status` takes only pids.
// KNOWN FAILURE: GAP: wait4 hands a core app the status of a child that is another owner's app.
#[test]
#[should_panic(expected = "wait crossed owners")]
fn a_wait_status_never_crosses_owners() {
    let w = home_started_notes();
    for parent in 0..N {
        if let Some(child) = w.wait(parent, -1) {
            assert!(w.table[child].owner == w.table[parent].owner, "wait crossed owners: pid {} took pid {}", w.table[parent].pid, w.table[child].pid);
        }
    }
}
