//! The ways something of one app can reach another app, as one list.
//!
//! An app is its owner (App::owner): a process it forked and a program it
//! started are the same app. Whatever passes between two owners passes by
//! one of the `Channel`s below, and each has a gate here. The place in the
//! runtime where the crossing happens calls the gate, with who is on each
//! side, and goes on only with the `Permit` it gets.
//!
//! A gate decides nothing of its own. It asks the rule that was there
//! already (loopback.rs `may_reach`, signal.rs `may_signal`, the Sentinel's
//! answer for a path) and turns its yes into a `Permit`. Where the runtime
//! has no rule today the gate always allows, and its name ends in
//! `_unchecked`: the crossing is on the list, and what it should ask is
//! still to be decided.
//!
//! Nothing here reads a clock, a global or app memory, and nothing
//! allocates. A `Permit` has no size.
use super::{loopback, signal};

/// Every way from one app to another.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Channel {
    // File names. The Sentinel decides each (system/sentinel/decide.rs `path_rule`).
    /// A name in /tmp that does not start with a dot. It was every
    /// app's; since each app has its own /tmp (paths.rs `resolve_for`) the
    /// rule gives it to nobody, and the variant stays as the row that says so.
    TmpCommons,
    /// A dot name in /tmp, for the image apps whose manifests name it (`tmp:`).
    TmpReserved,
    /// A name in /data that an image app's manifest shares with it (`data:`).
    DataShared,
    /// Another app's program files under /apps, /bin and /lib, to read.
    ProgramFiles,
    /// A /data file two apps have mapped shared: what one writes the other sees.
    SharedMapping,
    // Loopback (sockets.rs).
    /// A TCP connection to another app's listener.
    LoopbackStream,
    /// A datagram to another app's socket.
    LoopbackDatagram,
    /// /dev/violet/agent: a connection to the Agent's model listener.
    AgentModel,
    // Descriptors.
    /// A descriptor sent over a socketpair (SCM_RIGHTS).
    PassedDescriptor,
    /// The descriptors a program keeps when execve gives it another owner.
    ExecInherit,
    // Processes.
    /// kill and its relatives.
    Signal,
    /// A child's wait status, and SIGCHLD.
    ChildStatus,
    // /dev/violet/sys commands that carry something from app to app.
    /// The settings store: `get`, `get-prefix`, `set`.
    Settings,
    /// `notify`, and whoever reads the notices.
    Notice,
    /// What an app tells the top edge (`top say`, `playing`, `live`, ...).
    TopEdge,
    /// app-api: one app exposes calls, the Agent makes them.
    AppApi,
    /// The Agent reads the tree an app wrote of its page.
    UiTree,
    /// What is on the screen: `front`, `screenshot`, `picture`, `screen-share`.
    Screen,
    /// A touch made for the app in front (`gesture`).
    Gesture,
    /// One app starts or shows another: `open`, `launch`, `open-here`, `home`.
    Open,
    /// Facts about other apps: `running`, `memory`, `storage`, `diary`, ...
    AppFacts,
    /// One app ends, installs, removes or replaces another.
    Lifecycle,
}

/// One side of a crossing: the app, and the process of it.
#[derive(Clone, Copy)]
pub struct Party<'a> {
    pub owner: &'a str,
    pub pid: u32,
}

/// Whether the asking process is a core app now (Home, Settings, the
/// Agent: shield.rs ROLE_CORE). A core app that runs another app's program
/// itself is the one party a signal and an exit status cross owners for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Core {
    No,
    Yes,
}

/// That a gate allowed a crossing. Only a gate makes one, and it has no size.
/// It cannot be copied: the function that does the crossing takes it, so one
/// answer from a gate allows one act.
#[derive(PartialEq, Eq, Debug)]
pub struct Permit(());

/// Why a signal is raised: by the runtime itself (a timer, a child that
/// ended), or for an app that `signal` allowed.
pub enum Cause {
    Runtime,
    App(Permit),
}

/// The act `loopback_stream` and `agent_model` allow: the connection `end`
/// from `peer` waits on the listener.
#[inline]
pub fn offer(_: Permit, listener: &mut loopback::Listener, end: loopback::End, peer: (u32, u16), now: u64) -> Result<(), i32> {
    listener.offer(end, peer, now)
}

/// A TCP connection from `from` to a listener of `to` on `port`
/// (loopback.rs `may_reach_tcp`). `serves`: what `to` serves, which is its
/// manifest's words only if it is the system's own app (loopback.rs
/// `Serves`); `ladybird`: `from` is the browser.
#[inline]
pub fn loopback_stream(from: Party, to: Party, serves: loopback::Serves, port: u16, ladybird: bool) -> Option<Permit> {
    loopback::may_reach_tcp(from.owner == to.owner, serves, port, ladybird).then_some(Permit(()))
}

/// A datagram from `from` to a socket of `to` (loopback.rs `may_reach`).
#[inline]
pub fn loopback_datagram(from: Party, to: Party, serves: loopback::Serves) -> Option<Permit> {
    loopback::may_reach(from.owner == to.owner, serves).then_some(Permit(()))
}

/// The connection /dev/violet/agent makes from `_from` to whoever listens
/// on the model port. The caller has checked the capability `llm`; this is
/// the other half, that the listener is the Agent of the boot image.
#[inline]
pub fn agent_model(_from: Party, _to: Party, to_is_image_agent: bool) -> Option<Permit> {
    to_is_image_agent.then_some(Permit(()))
}

/// A signal from process `from` to process `to`. `chain` is `to`'s
/// ancestry, parent first. A process signals itself and its descendants
/// (signal.rs `may_signal`), and a descendant that is another owner's app
/// only if the sender is a core app.
#[inline]
pub fn signal(from: Party, core: Core, to: Party, chain: &[u32]) -> Option<Permit> {
    (signal::may_signal(from.pid, to.pid, chain) && (from.owner == to.owner || core == Core::Yes)).then_some(Permit(()))
}

/// The child whose wait status `parent` may take for wait4's argument
/// `pid` (signal.rs `wait_pick`, and its answers): only one in `children`,
/// the list of the processes `parent` itself forked, and one that ended as
/// another owner's app only if the parent is a core app.
#[inline]
pub fn child_status(parent: Party, core: Core, children: &[signal::Child], pid: i32) -> Result<Option<(usize, Permit)>, ()> {
    signal::wait_pick(children, pid, parent.pid, core == Core::Yes).map(|k| k.map(|k| (k, Permit(()))))
}

/// A path the Sentinel was asked about: its answer, errno and all.
#[inline]
pub fn file(sentinel: Result<(), i32>) -> Result<Permit, i32> {
    sentinel.map(|()| Permit(()))
}

/// A /dev/violet/sys command of channel `_ch` and what the command table
/// said to it.
#[inline]
pub fn command(_ch: Channel, verdict: Result<(), &'static str>) -> Result<Permit, &'static str> {
    verdict.map(|()| Permit(()))
}

/// A descriptor `_holder` sends over a socketpair, or takes from one.
/// Nothing is asked today: any kind of file travels, and the queue does not
/// say who sent it, so each end is gated alone.
#[inline]
pub fn passed_descriptor_unchecked(_holder: Party) -> Permit {
    Permit(())
}

/// The first descriptors that are not standard input, output or error.
pub const FIRST_OWN_FD: u32 = 3;

/// Descriptor `fd`, which process `from` holds, stays open in the program
/// execve starts as `to`. Inside one app that is as on Linux: every
/// descriptor (the caller then closes the ones marked close-on-exec). When
/// the owner changes, only standard input, output and error stay: what one
/// app opened does not become another's because it started the program.
#[inline]
pub fn exec_inherit(from: Party, to: Party, fd: u32) -> Option<Permit> {
    (from.owner == to.owner || fd < FIRST_OWN_FD).then_some(Permit(()))
}

/// `_holder` has a /data file mapped shared, so what any app writes to the
/// file is copied into its memory. Nothing is asked beyond the open.
#[inline]
pub fn shared_mapping_unchecked(_holder: Party) -> Permit {
    Permit(())
}

/// `_from` reads another app's program files. Nothing is asked of a read.
#[inline]
pub fn program_files_unchecked(_from: Party) -> Permit {
    Permit(())
}

/// The file channel a resolved path belongs to, by its name alone. None:
/// not a way between apps (a device, /proc, the runtime's own dot names).
/// A /data name is `DataShared` for every app but the one that owns it,
/// and a program file is `ProgramFiles` for every app but its own.
#[cfg(any(test, kani))]
pub fn of_path(path: &str) -> Option<Channel> {
    let first = |rest: &str| !rest.is_empty() && !rest.starts_with('/');
    if let Some(rest) = path.strip_prefix("/tmp/") {
        return first(rest).then_some(if rest.starts_with('.') { Channel::TmpReserved } else { Channel::TmpCommons });
    }
    if let Some(rest) = path.strip_prefix("/data/") {
        return (first(rest) && !rest.starts_with('.')).then_some(Channel::DataShared);
    }
    ["/apps/", "/bin/", "/lib/"].iter().any(|root| path.strip_prefix(root).is_some_and(first)).then_some(Channel::ProgramFiles)
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWNERS: [&str; 3] = ["", "notes", "music"];
    const PORTS: [u16; 5] = [0, loopback::AGENT_PORT, loopback::AGENT_PORT + 1, 7842, 57344];

    fn party(owner: &str, pid: u32) -> Party<'_> {
        Party { owner, pid }
    }

    #[test]
    fn the_loopback_gates_answer_as_the_rules_do() {
        for from in OWNERS {
            for to in OWNERS {
                // An app that is not there has the empty owner, and two of those are the same.
                let same = from == to;
                for (words, standing) in (0..8u8).flat_map(|w| [(w, loopback::Standing::System), (w, loopback::Standing::Public)]) {
                    let serves = loopback::Serves::of(words, standing);
                    // An installed app's words let no other app in.
                    if standing == loopback::Standing::Public && !same {
                        assert!(loopback_datagram(party(from, 7), party(to, 8), serves).is_none());
                    }
                    assert_eq!(loopback_datagram(party(from, 7), party(to, 8), serves).is_some(), loopback::may_reach(same, serves), "{from} {to} {serves:?}");
                    for port in PORTS {
                        for ladybird in [false, true] {
                            let rule = loopback::may_reach_tcp(same, serves, port, ladybird);
                            assert_eq!(loopback_stream(party(from, 7), party(to, 8), serves, port, ladybird).is_some(), rule, "{from} {to} {serves:?} {port} {ladybird}");
                        }
                    }
                }
            }
        }
        // The model port is closed to connect() even inside one app.
        assert_eq!(loopback_stream(party("agent", 1), party("agent", 1), loopback::Serves::of(loopback::SERVE_APPS, loopback::Standing::System), loopback::AGENT_PORT, true), None);
    }

    #[test]
    fn the_model_gate_is_the_listeners_identity() {
        assert!(agent_model(party("notes", 5), party("agent", 2), true).is_some());
        assert!(agent_model(party("agent", 2), party("agent", 2), false).is_none());
    }

    #[test]
    fn the_process_gates_answer_as_the_rules_do() {
        let chains: [&[u32]; 4] = [&[], &[1], &[2, 1], &[3, 2, 1]];
        for sender in 0..5u32 {
            for target in 0..5u32 {
                for chain in chains {
                    let descent = signal::may_signal(sender, target, chain);
                    // Inside one app, and from a core app: descent alone. From any other app to another owner: never.
                    assert_eq!(signal(party("notes", sender), Core::No, party("notes", target), chain).is_some(), descent, "{sender} {target} {chain:?}");
                    assert_eq!(signal(party("home", sender), Core::Yes, party("notes", target), chain).is_some(), descent, "{sender} {target} {chain:?}");
                    assert!(signal(party("maps", sender), Core::No, party("notes", target), chain).is_none(), "{sender} {target} {chain:?}");
                }
            }
        }
        let child = |pid, status| signal::Child { pid, status, exit_signal: signal::SIGCHLD, other: false };
        let lists: [&[signal::Child]; 4] = [&[], &[child(4, None)], &[child(4, None), child(5, Some(0x100))], &[child(4, Some(9)), child(5, Some(0))]];
        for children in lists {
            for pid in [-7, -3, -1, 0, 4, 5, 6] {
                let rule = signal::wait_pick(children, pid, 3, false);
                assert_eq!(child_status(party("notes", 3), Core::No, children, pid).map(|k| k.map(|(k, _)| k)), rule, "{children:?} {pid}");
                assert_eq!(child_status(party("home", 3), Core::Yes, children, pid).map(|k| k.map(|(k, _)| k)), rule, "{children:?} {pid}");
            }
        }
    }

    #[test]
    fn the_answer_gates_pass_the_answer_through() {
        assert!(file(Ok(())).is_ok());
        for errno in [-2, -13, -30] {
            assert_eq!(file(Err(errno)), Err(errno));
        }
        assert!(command(Channel::Settings, Ok(())).is_ok());
        assert_eq!(command(Channel::Settings, Err("error not allowed\n")), Err("error not allowed\n"));
    }

    /// Decision 2: an execve that changes the owner keeps 0, 1 and 2 only.
    #[test]
    fn a_descriptor_stays_across_execve_inside_one_app_only() {
        let (agent, tool) = (party("agent", 5), party("native-tools", 5));
        for fd in [0, 1, 2, 3, 4, 1023, u32::MAX] {
            assert!(exec_inherit(agent, party("agent", 5), fd).is_some());
            assert_eq!(exec_inherit(agent, tool, fd).is_some(), fd < 3, "{fd}");
        }
    }

    /// What is on the list with nothing asked. A change here is a change of
    /// what apps can do to each other, and belongs with a rule.
    #[test]
    fn what_has_no_rule_today_is_allowed_between_any_two_apps() {
        let (home, notes) = (party("home", 2), party("notes", 9));
        let _: Permit = passed_descriptor_unchecked(notes);
        let _: Permit = shared_mapping_unchecked(notes);
        let _: Permit = program_files_unchecked(notes);
        assert_eq!(core::mem::size_of::<Permit>(), 0);
        assert_eq!(core::mem::size_of::<Option<Permit>>(), 1);
    }

    #[test]
    fn a_path_is_of_one_file_channel_or_none() {
        use Channel::*;
        for (path, channel) in [
            ("/tmp/x", Some(TmpCommons)),
            ("/tmp/x/.y", Some(TmpCommons)),
            ("/tmp/.clip", Some(TmpReserved)),
            ("/tmp/.locomo.1/a", Some(TmpReserved)),
            ("/data/violet-note-titles", Some(DataShared)),
            ("/data/notes/a", Some(DataShared)),
            ("/data/.grants", None),
            ("/data/.publish-key", None),
            ("/apps/notes", Some(ProgramFiles)),
            ("/bin/python3", Some(ProgramFiles)),
            ("/lib/libc.so", Some(ProgramFiles)),
            ("/tmp", None),
            ("/tmp/", None),
            ("/data", None),
            ("/apps", None),
            ("/tmpx/a", None),
            ("/dev/violet/sys", None),
            ("/proc/self/status", None),
            ("/etc/hosts", None),
        ] {
            assert_eq!(of_path(path), channel, "{path}");
        }
    }
}
