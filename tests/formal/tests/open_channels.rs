//! Plain tests for G1 over the shipped gates of runtime/open/channels.rs
//! (included by `#[path]` in src/rules_channels.rs, not copied).
//!
//! They say the same two things as the Kani harnesses there, by counting
//! through the inputs, and they hold each fault as a concrete case:
//! 1. the rule of each gate as the code has it, over every port and every
//!    `serves` byte, with real owner names;
//! 2. the property the design wants, that no gate lets a public app reach
//!    another owner's app without consent.
//!
//! The gates with no rule (`_unchecked`) have no test of the second kind
//! here: each sees one app only, so no test on them can tell a right body
//! from a wrong one.

use violetos_formal::rules_channels::channels::{self, Channel, Core, Party, Permit};
use violetos_formal::rules_channels::loopback::{self, Serves, Standing, AGENT_PORT, SERVE_APPS, SERVE_LADYBIRD};

const STANDINGS: [Standing; 2] = [Standing::System, Standing::Public];
use violetos_formal::rules_channels::signal::{self, Child, SIGCHLD};

/// Owner names, the empty one among them (an app that is not there), and
/// two that differ only in length or in the last byte.
const OWNERS: [&str; 6] = ["", "notes", "note", "notez", "ladybird", "a-name-longer-than-four-bytes"];

fn party(owner: &str, pid: u32) -> Party<'_> {
    Party { owner, pid }
}

// ---- the rule of each gate, as the code has it ----

/// Every port, every byte of manifest words under both standings, both
/// `ladybird` values, same owner and not: 268 million calls of the shipped
/// gate. An installed app's words open nothing to another app (decision 3).
#[test]
fn loopback_stream_rule_for_every_port_and_serves_byte() {
    for (from, to) in [("notes", "notes"), ("notes", "music"), ("", ""), ("", "music")] {
        let same = from == to;
        for (words, standing) in (0..=u8::MAX).flat_map(|w| STANDINGS.map(|s| (w, s))) {
            let serves = Serves::of(words, standing);
            let system = standing == Standing::System;
            let declared_apps = system && words & SERVE_APPS != 0;
            for ladybird in [false, true] {
                let declared = declared_apps || (system && ladybird && words & SERVE_LADYBIRD != 0);
                for port in 0..=u16::MAX {
                    let permit = channels::loopback_stream(party(from, 7), party(to, 8), serves, port, ladybird).is_some();
                    assert_eq!(permit, port != AGENT_PORT && (same || declared), "{from} {to} {serves:?} {port} {ladybird}");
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
            for (words, standing) in (0..=u8::MAX).flat_map(|w| STANDINGS.map(|s| (w, s))) {
                let serves = Serves::of(words, standing);
                let system = standing == Standing::System;
                for (p, q) in [(0, 0), (7, 7), (7, 8), (u32::MAX, 1)] {
                    let datagram = channels::loopback_datagram(party(from, p), party(to, q), serves).is_some();
                    assert_eq!(datagram, from == to || (system && words & SERVE_APPS != 0), "{from} {to} {serves:?}");
                    for ladybird in [false, true] {
                        let stream = channels::loopback_stream(party(from, p), party(to, q), serves, 8080, ladybird).is_some();
                        assert_eq!(stream, from == to || (system && (words & SERVE_APPS != 0 || (ladybird && words & SERVE_LADYBIRD != 0))), "{from} {to} {serves:?} {ladybird}");
                        // G1: across owners only as the receiver's manifest says.
                        if stream && from != to {
                            assert!(system && words & (SERVE_APPS | SERVE_LADYBIRD) != 0);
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
                let descent = to == from || chain.iter().any(|&p| p == from);
                assert_eq!(descent, signal::may_signal(from, to, chain));
                for (a, b) in [("notes", "notes"), ("notes", "note"), ("home", "notes"), ("", "notes")] {
                    for core in [Core::No, Core::Yes] {
                        let permit = channels::signal(party(a, from), core, party(b, to), chain).is_some();
                        assert_eq!(permit, descent && (a == b || core == Core::Yes), "{a} {from} {b} {to} {chain:?}");
                    }
                }
            }
        }
    }
}

/// Every list of up to 3 children with pids from 4..7, ended or not, and
/// wait4 arguments on both sides of every case.
#[test]
fn child_status_rule_is_a_named_ended_child_of_the_list() {
    let one: Vec<Child> = (4..7u32).flat_map(|pid| [(None, false), (Some(0x100), false), (Some(0x100), true)].map(|(status, other)| Child { pid, status, exit_signal: SIGCHLD, other })).collect();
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
            for core in [Core::No, Core::Yes] {
                let named = |c: &Child| (core == Core::Yes || !c.other) && (pid == -1 || pid == 0 || (pid > 0 && c.pid == pid as u32) || (pid < -1 && pid.unsigned_abs() == me));
                let first = children.iter().position(|c| named(c) && c.status.is_some());
                let got = channels::child_status(party("notes", me), core, children, pid).map(|k| k.map(|(k, _)| k));
                match got {
                    Ok(Some(k)) => {
                        assert_eq!(Some(k), first, "{children:?} {pid}");
                        // An exit status crosses owners only to a core app.
                        assert!(!children[k].other || core == Core::Yes);
                    }
                    Ok(None) => assert!(first.is_none() && children.iter().any(named), "{children:?} {pid}"),
                    Err(()) => assert!(!children.iter().any(named), "{children:?} {pid}"),
                }
                assert_eq!(got, signal::wait_pick(children, pid, me, core == Core::Yes));
            }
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

/// The Agent (pid 2, core) forked pid 5, which ran its build tool by execve
/// and so became that app (manifest.rs `exec_identity`); the tool forked
/// pid 6. Notes (pid 7) is a plain app with a child of its own, pid 8.
#[test]
fn a_signal_crosses_owners_only_from_a_core_ancestor() {
    let (agent, tool, tool_child, notes, notes_child) = (party("agent", 2), party("native-tools", 5), party("native-tools", 6), party("notes", 7), party("notes", 8));
    // The core app that started it ends it, and its children.
    assert!(channels::signal(agent, Core::Yes, tool, &[2]).is_some());
    assert!(channels::signal(agent, Core::Yes, tool_child, &[5, 2]).is_some());
    // Not an app it did not start, core or not.
    assert!(channels::signal(agent, Core::Yes, notes, &[]).is_none());
    // A plain app: its own processes, and nobody else's even by descent.
    assert!(channels::signal(notes, Core::No, notes_child, &[7]).is_some());
    assert!(channels::signal(notes, Core::No, party("maps", 8), &[7]).is_none(), "a descendant that is another app");
    // The started app does not reach back.
    assert!(channels::signal(tool, Core::No, agent, &[]).is_none());
}

/// The same for an exit status: a child that ended as another owner's app
/// is the core app's to wait for, and no child at all of any other parent.
#[test]
fn an_exit_status_crosses_owners_only_to_a_core_parent() {
    let children = [Child { pid: 5, status: Some(9), exit_signal: SIGCHLD, other: true }, Child { pid: 6, status: Some(0), exit_signal: SIGCHLD, other: false }];
    assert_eq!(channels::child_status(party("agent", 2), Core::Yes, &children, -1).map(|k| k.map(|(k, _)| k)), Ok(Some(0)));
    assert_eq!(channels::child_status(party("notes", 2), Core::No, &children, -1).map(|k| k.map(|(k, _)| k)), Ok(Some(1)));
    assert_eq!(channels::child_status(party("notes", 2), Core::No, &children, 5).map(|k| k.map(|(k, _)| k)), Err(()), "ECHILD: not its child");
    assert_eq!(channels::child_status(party("notes", 2), Core::No, &children[..1], -1).map(|k| k.map(|(k, _)| k)), Err(()));
}

/// Decision 2: what an app holds open does not become another app's
/// because it started that app's program. Standard input, output and error
/// are what a launcher hands over on purpose.
#[test]
fn a_descriptor_crosses_owners_at_execve_only_as_0_1_or_2() {
    let owners = ["home", "agent", "notes", "native-tools", "~1a2b3c4d", ""];
    for from in owners {
        for to in owners {
            for fd in [0, 1, 2, 3, 4, 63, 1023, u32::MAX] {
                let kept = channels::exec_inherit(party(from, 5), party(to, 5), fd).is_some();
                assert_eq!(kept, from == to || fd < 3, "{from} to {to}, descriptor {fd}");
            }
        }
    }
}
