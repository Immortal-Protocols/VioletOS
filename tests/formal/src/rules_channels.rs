//! G1 of docs/open-runtime-provable.md for the gates of
//! runtime/open/channels.rs: what passes from one app to another.
//!
//! The shipped files are included by `#[path]`, not copied: channels.rs,
//! and the two rule files it asks (loopback.rs, signal.rs). signal.rs
//! needs `super::vma`, which is the crate's own.
//!
//! Two kinds of statement are made for every gate.
//!
//! 1. The rule as the code has it: "two apps with different owners get no
//!    Permit unless ...". These harnesses pass.
//! 2. The property the design wants: no gate lets a public app reach an
//!    app of another owner without the user's consent (a system prompt or
//!    a manifest entry). Where the code does not have it, and the gate is
//!    given both apps so the statement can be made over the gate itself,
//!    the harness is kept, marked KNOWN FAILURE. A gate that sees one app
//!    only cannot refuse a crossing whatever its body is, so a harness on
//!    it would fail for every body and says nothing. Those gates have no
//!    harness of this kind: passed_descriptor_unchecked,
//!    shared_mapping_unchecked and program_files_unchecked. The gate
//!    agent_model is not given the caller's capability either, so "needs
//!    the capability `llm`" is not stated here: its caller checks it.
//!
//! What each gate needs to say yes, as proved below:
//!
//! | gate | different owners get a Permit only if |
//! |---|---|
//! | loopback_stream | the port is not AGENT_PORT, and the receiver is the system's own app whose manifest says `serve: apps`, or says `serve: ladybird` and the sender is the browser |
//! | loopback_datagram | the receiver is the system's own app and its manifest says `serve: apps` |
//! | agent_model | the listener is the image's Agent. The gate does not see the caller's `llm` capability |
//! | signal | the sender is a core app, and is in the target's ancestry |
//! | child_status | the parent is a core app, and the child is in its own list, has ended and matches wait4's pid |
//! | file | the Sentinel said yes. The gate adds nothing |
//! | command | the command table said yes. The gate adds nothing and ignores the channel |
//! | passed_descriptor_unchecked | always |
//! | exec_inherit_unchecked | always |
//! | shared_mapping_unchecked | always |
//! | program_files_unchecked | always |
//!
//! The `_unchecked` gates and what calls them (December 31, 2026):
//! - passed_descriptor_unchecked: sockets.rs, sendmsg with SCM_RIGHTS
//!   (about line 1195) and recvmsg taking the queued descriptors (about
//!   line 1261). Also tests/integration/scenarios/channels.rs.
//! - exec_inherit_unchecked: syscall.rs execve, after exec_identity
//!   (about line 4564). Also tests/integration/scenarios/channels.rs.
//! - shared_mapping_unchecked: syscall.rs shared_maps, AArch64 only
//!   (about line 2507).
//! - program_files_unchecked: no caller. The read goes through
//!   manifest.rs path_allowed and so through the gate `file`.
//! The gate `command` has no caller in the runtime either.
//!
//! The plain tests over the same gates are in tests/open_channels.rs.

pub use crate::vma;

#[path = "../../../runtime/open/loopback.rs"]
pub mod loopback;
#[path = "../../../runtime/open/signal.rs"]
pub mod signal;
#[path = "../../../runtime/open/channels.rs"]
pub mod channels;

/// Whether a gate gave its Permit. A gate with no rule returns a bare
/// `Permit`, which is always a yes. A gate with a rule returns an
/// `Option<Permit>`. Both are read here, so a harness written over a gate
/// with no rule still compiles, and can pass, on the day the gate gets one.
pub trait Granted {
    fn granted(&self) -> bool;
}
impl Granted for channels::Permit {
    fn granted(&self) -> bool {
        true
    }
}
impl Granted for Option<channels::Permit> {
    fn granted(&self) -> bool {
        self.is_some()
    }
}

#[cfg(kani)]
mod proofs {
    use super::channels::{self, Channel, Core, Party};
    use super::loopback::{Serves, Standing, AGENT_PORT, SERVE_APPS, SERVE_LADYBIRD};

    /// Any words of a manifest, under either standing.
    fn any_serves() -> (u8, bool, Serves) {
        let (words, system): (u8, bool) = (kani::any(), kani::any());
        (words, system, Serves::of(words, if system { Standing::System } else { Standing::Public }))
    }
    use super::signal::Child;
    use super::Granted;

    /// An owner name: up to 4 ASCII bytes, any of them, any length 0 to 4.
    /// The gates only compare owners for equality, so the bytes matter
    /// only as equal or not. Longer names and names that are not ASCII are
    /// not covered. The empty name is (an app that is not there).
    struct Name {
        bytes: [u8; 4],
        len: usize,
    }
    impl Name {
        fn any() -> Name {
            let bytes: [u8; 4] = kani::any();
            let len: usize = kani::any();
            kani::assume(len <= 4);
            kani::assume(bytes[0] < 0x80 && bytes[1] < 0x80 && bytes[2] < 0x80 && bytes[3] < 0x80);
            Name { bytes, len }
        }
        fn as_str(&self) -> &str {
            // ASCII bytes are valid UTF-8 (assumed above).
            unsafe { core::str::from_utf8_unchecked(&self.bytes[..self.len]) }
        }
        /// Equality said without the string compare the gate uses.
        fn same(&self, other: &Name) -> bool {
            if self.len != other.len {
                return false;
            }
            let mut k = 0;
            while k < 4 {
                if k < self.len && self.bytes[k] != other.bytes[k] {
                    return false;
                }
                k += 1;
            }
            true
        }
    }

    // ---- the rule of each gate, as the code has it ----

    // Bound: owners of up to 4 ASCII bytes. Every pid, every byte of
    // manifest words under either standing, every port, both values of
    // `ladybird`.
    // Two apps with different owners get no Permit unless the port is not
    // the model port and the receiver is the system's own app whose
    // manifest says it serves apps, or serves the browser and the sender is
    // the browser. An installed app's words open nothing (decision 3).
    #[kani::proof]
    #[kani::unwind(6)]
    fn kani_channels_loopback_stream_rule() {
        let (a, b) = (Name::any(), Name::any());
        let from = Party { owner: a.as_str(), pid: kani::any() };
        let to = Party { owner: b.as_str(), pid: kani::any() };
        let (words, system, serves) = any_serves();
        let (port, ladybird): (u16, bool) = (kani::any(), kani::any());
        let permit = channels::loopback_stream(from, to, serves, port, ladybird).is_some();
        let declared = system && (words & SERVE_APPS != 0 || (ladybird && words & SERVE_LADYBIRD != 0));
        assert_eq!(permit, port != AGENT_PORT && (a.same(&b) || declared));
        // G1: another owner's listener is reached only as the manifest of
        // one of the system's own apps says.
        if permit && !a.same(&b) {
            assert!(declared && system);
        }
        // The model port is closed to every connect, inside one app too.
        if port == AGENT_PORT {
            assert!(!permit);
        }
    }

    // Bound: owners of up to 4 ASCII bytes. Every pid, every byte of
    // manifest words under either standing.
    // Two apps with different owners get no Permit unless the receiver is
    // the system's own app and its manifest says it serves apps.
    #[kani::proof]
    #[kani::unwind(6)]
    fn kani_channels_loopback_datagram_rule() {
        let (a, b) = (Name::any(), Name::any());
        let from = Party { owner: a.as_str(), pid: kani::any() };
        let to = Party { owner: b.as_str(), pid: kani::any() };
        let (words, system, serves) = any_serves();
        let permit = channels::loopback_datagram(from, to, serves).is_some();
        assert_eq!(permit, a.same(&b) || (system && words & SERVE_APPS != 0));
        if permit && !a.same(&b) {
            assert!(system && words & SERVE_APPS != 0);
        }
        // What an installed app serves is the network word and no other.
        if !system {
            assert!(!serves.apps() && !serves.ladybird() && serves.lan() == (words & super::loopback::SERVE_LAN != 0));
        }
    }

    // Bound: owners of up to 4 ASCII bytes. Every pid.
    // Any two apps get a Permit exactly when the listener is the image's
    // Agent. The owners and the caller's capability are not asked.
    #[kani::proof]
    #[kani::unwind(6)]
    fn kani_channels_agent_model_rule() {
        let (a, b) = (Name::any(), Name::any());
        let from = Party { owner: a.as_str(), pid: kani::any() };
        let to = Party { owner: b.as_str(), pid: kani::any() };
        let to_is_image_agent: bool = kani::any();
        assert_eq!(channels::agent_model(from, to, to_is_image_agent).is_some(), to_is_image_agent);
    }

    fn any_core() -> Core {
        if kani::any() { Core::Yes } else { Core::No }
    }

    // Bound: an ancestry of up to 4 pids, any values. Every sender and
    // target pid, owners of up to 4 ASCII bytes, core or not. Longer
    // ancestries are not covered (the runtime builds up to MAX_APPS * 2).
    // A Permit exactly when the sender is the target or is in the target's
    // ancestry, and the two are one app or the sender is a core app.
    #[kani::proof]
    #[kani::unwind(6)]
    fn kani_channels_signal_rule() {
        let (a, b) = (Name::any(), Name::any());
        let (from, to) = (Party { owner: a.as_str(), pid: kani::any() }, Party { owner: b.as_str(), pid: kani::any() });
        let core = any_core();
        let chain: [u32; 4] = kani::any();
        let len: usize = kani::any();
        kani::assume(len <= 4);
        let permit = channels::signal(from, core, to, &chain[..len]).is_some();
        let mut ancestor = false;
        let mut k = 0;
        while k < 4 {
            if k < len && chain[k] == from.pid {
                ancestor = true;
            }
            k += 1;
        }
        assert_eq!(permit, (to.pid == from.pid || ancestor) && (a.same(&b) || core == Core::Yes));
    }

    // Bound: as above.
    // The property the design wants, over the shipped gate and its own
    // arguments: a signal reaches another owner's app only from a core app
    // that is its ancestor. From any other app it stays inside the app.
    #[kani::proof]
    #[kani::unwind(6)]
    fn kani_channels_signal_crosses_owners_only_from_a_core_ancestor() {
        let (a, b) = (Name::any(), Name::any());
        let (from, to) = (Party { owner: a.as_str(), pid: kani::any() }, Party { owner: b.as_str(), pid: kani::any() });
        let core = any_core();
        let chain: [u32; 4] = kani::any();
        let len: usize = kani::any();
        kani::assume(len <= 4);
        let permit = channels::signal(from, core, to, &chain[..len]).is_some();
        kani::cover!(permit && !a.same(&b));
        if permit && !a.same(&b) {
            assert!(core == Core::Yes);
        }
        if core == Core::No && permit {
            assert!(a.same(&b));
        }
    }

    fn any_child() -> Child {
        Child { pid: kani::any(), status: if kani::any() { Some(kani::any()) } else { None }, exit_signal: kani::any(), other: kani::any() }
    }

    // Bound: a list of up to 3 children, any contents. Every wait4
    // argument and parent pid, core or not. Longer lists are not covered
    // (the runtime allows 64).
    // The status a parent may take is of a child in its own list, that has
    // ended, that wait4's argument names, and the first such. One that
    // ended as another owner's app counts only for a core app: for any
    // other parent it is not a child at all. With none ended it waits,
    // with none named it gets ECHILD.
    #[kani::proof]
    #[kani::unwind(5)]
    fn kani_channels_child_status_rule() {
        let name = Name::any();
        let parent = Party { owner: name.as_str(), pid: kani::any() };
        let core = any_core();
        let children = [any_child(), any_child(), any_child()];
        let len: usize = kani::any();
        kani::assume(len <= 3);
        let pid: i32 = kani::any();
        let named = |c: &Child| {
            (core == Core::Yes || !c.other) && (pid == -1 || pid == 0 || (pid > 0 && c.pid == pid as u32) || (pid < -1 && pid.unsigned_abs() == parent.pid))
        };
        let (mut any_named, mut first_ended) = (false, None);
        let mut k = 0;
        while k < 3 {
            if k < len && named(&children[k]) {
                any_named = true;
                if first_ended.is_none() && children[k].status.is_some() {
                    first_ended = Some(k);
                }
            }
            k += 1;
        }
        match channels::child_status(parent, core, &children[..len], pid) {
            Ok(Some((k, _permit))) => {
                assert!(k < len);
                assert!(children[k].status.is_some());
                assert!(named(&children[k]));
                assert_eq!(first_ended, Some(k));
                // The property the design wants: an exit status crosses owners only to a core app.
                assert!(!children[k].other || core == Core::Yes);
            }
            Ok(None) => assert!(any_named && first_ended.is_none()),
            Err(()) => assert!(!any_named),
        }
    }

    // Bound: none. Every errno value.
    // A Permit exactly when the Sentinel said yes, and its errno unchanged
    // when it said no.
    #[kani::proof]
    fn kani_channels_file_rule() {
        let errno: i32 = kani::any();
        let sentinel: Result<(), i32> = if kani::any() { Ok(()) } else { Err(errno) };
        match channels::file(sentinel) {
            Ok(_permit) => assert!(sentinel.is_ok()),
            Err(e) => assert!(sentinel == Err(e) && e == errno),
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

    // Bound: the 22 channels, and two refusal texts.
    // A Permit exactly when the command table said yes, whatever the
    // channel, and the refusal unchanged when it said no.
    #[kani::proof]
    fn kani_channels_command_rule() {
        let k: usize = kani::any();
        kani::assume(k < CHANNELS.len());
        // The list above is the whole enum: the last is the 22nd.
        assert!(CHANNELS[k] as u8 as usize == k);
        let text: &'static str = if kani::any() { "error not allowed\n" } else { "error locked\n" };
        let verdict: Result<(), &'static str> = if kani::any() { Ok(()) } else { Err(text) };
        match channels::command(CHANNELS[k], verdict) {
            Ok(_permit) => assert!(verdict.is_ok()),
            Err(e) => assert!(verdict.is_err() && core::ptr::eq(e, text)),
        }
    }

    // ---- the property the design wants ----

    // Bound: owners of up to 4 ASCII bytes, every pid on each side.
    // The one gate with no rule that is given both apps, so the statement
    // is made over the shipped gate and its own arguments: it refuses a
    // crossing between two different owners. It fails today because the
    // gate always allows. It passes on the day the gate refuses every
    // execve that changes the owner, and it fails again if a later rule
    // lets some of them through, which is then the time to restate it.
    // Only a core app's execve changes the owner today (manifest.rs
    // `exec_identity`). In the tree that is the Agent running its native
    // build tool; Home, Settings and the Agent open an app by a command,
    // and the runtime makes that process with fresh descriptors. What the
    // gate is to ask is decided (docs/open-runtime-provable.md, decision
    // 2) and not built. This harness does not say
    // that some app reaches the crossing: the gate's caller is not here.
    // KNOWN FAILURE: GAP: exec_inherit_unchecked has no rule, so every descriptor stays open when execve changes the owner.
    #[kani::proof]
    #[kani::unwind(6)]
    fn kani_channels_exec_inherit_refuses_another_owner() {
        let (a, b) = (Name::any(), Name::any());
        let from = Party { owner: a.as_str(), pid: kani::any() };
        let to = Party { owner: b.as_str(), pid: kani::any() };
        kani::assume(!a.same(&b));
        assert!(!channels::exec_inherit_unchecked(from, to).granted());
    }
}
