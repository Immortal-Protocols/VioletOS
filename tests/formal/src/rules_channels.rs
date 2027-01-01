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
//! | loopback_stream | the port is not AGENT_PORT, and the receiver's manifest says `serve: apps`, or says `serve: ladybird` and the sender is the browser |
//! | loopback_datagram | the receiver's manifest says `serve: apps` |
//! | agent_model | the listener is the image's Agent. The gate does not see the caller's `llm` capability |
//! | signal | the sender is the target or in the target's ancestry. Owners are not asked |
//! | child_status | the child is in the parent's own list, has ended and matches wait4's pid. Owners are not asked |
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

/// A small phone for the process gates: who forked whom, and whose app
/// each process is. The gates `signal` and `child_status` take pids only,
/// so a statement about owners needs the table the pids come from.
///
/// This is a model, not shipped code. It follows syscall.rs: `chain` walks
/// parents as `descends` does, `children` is `App::sig.children` (the
/// processes a parent forked and has not waited for). The gate itself is
/// the shipped one. So a statement here that names owners is about the
/// shipped gate given this model of fork and exec, not about syscall.rs.
pub mod world {
    use super::channels::{self, Party, Permit};
    use super::signal::{Child, SIGCHLD};

    /// Processes in the table.
    pub const N: usize = 4;

    #[derive(Clone, Copy, Debug)]
    pub struct Process {
        pub pid: u32,
        /// The parent's pid. 0: none (an app the runtime launched). It may
        /// also name a process that has ended and is not in the table.
        pub ppid: u32,
        /// The app, as a number. Equal numbers are equal `App::owner`s.
        pub owner: u32,
        /// Home, Settings or the Agent (shield.rs ROLE_CORE). Every other
        /// app is public.
        pub core: bool,
        /// Its wait status if it has ended and its parent has not waited.
        pub ended: Option<u32>,
    }

    #[derive(Clone, Copy, Debug)]
    pub struct World {
        pub table: [Process; N],
    }

    impl World {
        /// Pids are not 0 and no two processes share one (mod.rs next_pid
        /// only counts up).
        pub fn well_formed(&self) -> bool {
            let mut k = 0;
            while k < N {
                if self.table[k].pid == 0 {
                    return false;
                }
                let mut j = k + 1;
                while j < N {
                    if self.table[j].pid == self.table[k].pid {
                        return false;
                    }
                    j += 1;
                }
                k += 1;
            }
            true
        }

        /// What fork and execve leave, as read from syscall.rs and
        /// manifest.rs `exec_identity`. Assumed here, not proved.
        /// - Whether an app is core follows from its owner.
        /// - A process whose parent is public is the parent's app: fork
        ///   copies the owner, and a public app's execve keeps it.
        /// A child of a core app can be any app: a core app's execve of
        /// another app's program takes that app's owner.
        /// The second line also assumes that a core process which becomes
        /// another app by execve has no children of its own at that time.
        pub fn as_fork_and_exec_leave_it(&self) -> bool {
            let mut k = 0;
            while k < N {
                let p = self.table[k];
                let mut j = 0;
                while j < N {
                    let q = self.table[j];
                    if p.owner == q.owner && p.core != q.core {
                        return false;
                    }
                    if p.ppid == q.pid && !q.core && p.owner != q.owner {
                        return false;
                    }
                    j += 1;
                }
                k += 1;
            }
            true
        }

        fn ppid_of(&self, pid: u32) -> u32 {
            let mut k = 0;
            while k < N {
                if self.table[k].pid == pid {
                    return self.table[k].ppid;
                }
                k += 1;
            }
            0
        }

        /// The ancestry of `pid`, parent first, as syscall.rs `descends`
        /// builds it. It walks N steps where the runtime walks
        /// MAX_APPS * 2: enough for every ancestor a table of N can hold.
        pub fn chain(&self, pid: u32) -> ([u32; N], usize) {
            let mut chain = [0u32; N];
            let mut len = 0;
            let mut p = pid;
            while len < N {
                p = self.ppid_of(p);
                if p == 0 {
                    break;
                }
                chain[len] = p;
                len += 1;
            }
            (chain, len)
        }

        /// kill from process `from` to process `to` (indexes of the table):
        /// the shipped gate, asked as syscall.rs `descends` asks it.
        pub fn kill(&self, from: usize, to: usize) -> Option<Permit> {
            let (chain, len) = self.chain(self.table[to].pid);
            channels::signal(self.table[from].pid, self.table[to].pid, &chain[..len])
        }

        /// The children list of `parent`, and the table index of each.
        pub fn children(&self, parent: usize) -> ([Child; N], [usize; N], usize) {
            let mut list = [Child { pid: 0, status: None, exit_signal: SIGCHLD }; N];
            let mut index = [0usize; N];
            let mut len = 0;
            let mut k = 0;
            while k < N {
                if k != parent && self.table[k].ppid == self.table[parent].pid {
                    list[len] = Child { pid: self.table[k].pid, status: self.table[k].ended, exit_signal: SIGCHLD };
                    index[len] = k;
                    len += 1;
                }
                k += 1;
            }
            (list, index, len)
        }

        /// wait4(`pid`) by process `parent`: the table index of the child
        /// whose status the shipped gate lets it take, if any.
        pub fn wait(&self, parent: usize, pid: i32) -> Option<usize> {
            let (list, index, len) = self.children(parent);
            let party = Party { owner: "", pid: self.table[parent].pid };
            match channels::child_status(party, &list[..len], pid) {
                Ok(Some((k, _permit))) => Some(index[k]),
                _ => None,
            }
        }
    }
}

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
    use super::channels::{self, Channel, Party};
    use super::loopback::{AGENT_PORT, SERVE_APPS, SERVE_LADYBIRD};
    use super::signal::Child;
    use super::world::{Process, World, N};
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

    // Bound: owners of up to 4 ASCII bytes. Every pid, every `serves`
    // byte, every port, both values of `ladybird`.
    // Two apps with different owners get no Permit unless the port is not
    // the model port and the receiver serves apps, or serves the browser
    // and the sender is the browser.
    #[kani::proof]
    #[kani::unwind(6)]
    fn kani_channels_loopback_stream_rule() {
        let (a, b) = (Name::any(), Name::any());
        let from = Party { owner: a.as_str(), pid: kani::any() };
        let to = Party { owner: b.as_str(), pid: kani::any() };
        let (serves, port, ladybird): (u8, u16, bool) = (kani::any(), kani::any(), kani::any());
        let permit = channels::loopback_stream(from, to, serves, port, ladybird).is_some();
        let declared = serves & SERVE_APPS != 0 || (ladybird && serves & SERVE_LADYBIRD != 0);
        assert_eq!(permit, port != AGENT_PORT && (a.same(&b) || declared));
        // G1: another owner's listener is reached only as its manifest says.
        if permit && !a.same(&b) {
            assert!(declared);
        }
        // The model port is closed to every connect, inside one app too.
        if port == AGENT_PORT {
            assert!(!permit);
        }
    }

    // Bound: owners of up to 4 ASCII bytes. Every pid and `serves` byte.
    // Two apps with different owners get no Permit unless the receiver
    // serves apps.
    #[kani::proof]
    #[kani::unwind(6)]
    fn kani_channels_loopback_datagram_rule() {
        let (a, b) = (Name::any(), Name::any());
        let from = Party { owner: a.as_str(), pid: kani::any() };
        let to = Party { owner: b.as_str(), pid: kani::any() };
        let serves: u8 = kani::any();
        let permit = channels::loopback_datagram(from, to, serves).is_some();
        assert_eq!(permit, a.same(&b) || serves & SERVE_APPS != 0);
        if permit && !a.same(&b) {
            assert!(serves & SERVE_APPS != 0);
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

    // Bound: an ancestry of up to 4 pids, any values. Every sender and
    // target pid. Longer ancestries are not covered (the runtime builds up
    // to MAX_APPS * 2).
    // A Permit exactly when the sender is the target or is in the
    // target's ancestry.
    #[kani::proof]
    #[kani::unwind(6)]
    fn kani_channels_signal_rule() {
        let (from, to): (u32, u32) = (kani::any(), kani::any());
        let chain: [u32; 4] = kani::any();
        let len: usize = kani::any();
        kani::assume(len <= 4);
        let permit = channels::signal(from, to, &chain[..len]).is_some();
        let mut ancestor = false;
        let mut k = 0;
        while k < 4 {
            if k < len && chain[k] == from {
                ancestor = true;
            }
            k += 1;
        }
        assert_eq!(permit, to == from || ancestor);
    }

    fn any_child() -> Child {
        Child { pid: kani::any(), status: if kani::any() { Some(kani::any()) } else { None }, exit_signal: kani::any() }
    }

    // Bound: a list of up to 3 children, any contents. Every wait4
    // argument and parent pid. Longer lists are not covered (the runtime
    // allows 64).
    // The status a parent may take is of a child in its own list, that has
    // ended, that wait4's argument names, and the first such. With none
    // ended it waits, with none named it gets ECHILD.
    #[kani::proof]
    #[kani::unwind(5)]
    fn kani_channels_child_status_rule() {
        let name = Name::any();
        let parent = Party { owner: name.as_str(), pid: kani::any() };
        let children = [any_child(), any_child(), any_child()];
        let len: usize = kani::any();
        kani::assume(len <= 3);
        let pid: i32 = kani::any();
        let named = |c: &Child| pid == -1 || pid == 0 || (pid > 0 && c.pid == pid as u32) || (pid < -1 && pid.unsigned_abs() == parent.pid);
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
        match channels::child_status(parent, &children[..len], pid) {
            Ok(Some((k, _permit))) => {
                assert!(k < len);
                assert!(children[k].status.is_some());
                assert!(named(&children[k]));
                assert_eq!(first_ended, Some(k));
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

    fn any_world() -> World {
        let any_process = || Process { pid: kani::any(), ppid: kani::any(), owner: kani::any(), core: kani::any(), ended: if kani::any() { Some(kani::any()) } else { None } };
        let w = World { table: [any_process(), any_process(), any_process(), any_process()] };
        kani::assume(w.well_formed());
        kani::assume(w.as_fork_and_exec_leave_it());
        w
    }

    // The four harnesses from here to kani_channels_child_status_public_parent_stays_in_owner
    // share one limit. The shipped gates `signal` and `child_status` take
    // only pids. They are never told an owner. The owners in these
    // harnesses come from `world::World`, a model of fork and exec written
    // in this file, with the rule `as_fork_and_exec_leave_it` assumed and
    // not proved. Each result is about the shipped gate on that model, not
    // about what syscall.rs does on a phone.

    // Bound: a table of 4 processes (world::N), every pid, parent, owner
    // and core flag. Larger process trees are not covered. Threads and
    // vfork children are not modelled.
    // Owners come from a model of fork and exec written in this file. The
    // gate `signal` itself takes only the two pids and the ancestry.
    // Wanted: kill never reaches an app of another owner. It does: the
    // rule is ancestry alone, and a child of a core app can be another
    // app. That is also how Home ends an app it started, so whether it is
    // wrong is a decision to make, and no shipped rule says either way.
    // KNOWN FAILURE: GAP: kill is pid ancestry only, so a core app's kill reaches the other app its child became.
    #[kani::proof]
    #[kani::unwind(6)]
    fn kani_channels_signal_never_crosses_owners() {
        let w = any_world();
        let (from, to): (usize, usize) = (kani::any(), kani::any());
        kani::assume(from < N && to < N);
        if w.kill(from, to).is_some() {
            assert!(w.table[from].owner == w.table[to].owner);
        }
    }

    // Bound: as above, 4 processes.
    // Owners come from a model of fork and exec written in this file. The
    // gate `signal` itself takes only the two pids and the ancestry.
    // A public app's kill stays inside its own app, given what fork and
    // execve leave (`World::as_fork_and_exec_leave_it`, assumed). It holds
    // only under that assumption.
    #[kani::proof]
    #[kani::unwind(6)]
    fn kani_channels_signal_public_sender_stays_in_owner() {
        let w = any_world();
        let (from, to): (usize, usize) = (kani::any(), kani::any());
        kani::assume(from < N && to < N);
        kani::assume(!w.table[from].core);
        let permit = w.kill(from, to).is_some();
        // The assumptions leave a public app a child to signal.
        kani::cover!(permit && from != to);
        if permit {
            assert!(w.table[from].owner == w.table[to].owner);
        }
    }

    // Bound: as above, 4 processes, every wait4 argument.
    // Owners come from a model of fork and exec written in this file. The
    // gate `child_status` itself takes only pids: the parent's, the
    // children's and wait4's argument. (`World::wait` hands it a Party
    // with an empty owner, and the gate reads only its pid.)
    // Wanted: a wait status never passes to another owner. It does, from
    // the other app a core app's child became to the core app. That is
    // also how Home learns that an app it started has ended, so whether it
    // is wrong is a decision to make.
    // KNOWN FAILURE: GAP: wait4 hands a core app the status of a child that is another owner's app.
    #[kani::proof]
    #[kani::unwind(6)]
    fn kani_channels_child_status_never_crosses_owners() {
        let w = any_world();
        let parent: usize = kani::any();
        kani::assume(parent < N);
        if let Some(child) = w.wait(parent, kani::any()) {
            assert!(w.table[child].owner == w.table[parent].owner);
        }
    }

    // Bound: as above, 4 processes, every wait4 argument.
    // Owners come from a model of fork and exec written in this file. The
    // gate `child_status` itself takes only pids.
    // A public app takes the wait status of its own app's processes only,
    // under the same assumption, and only under it.
    #[kani::proof]
    #[kani::unwind(6)]
    fn kani_channels_child_status_public_parent_stays_in_owner() {
        let w = any_world();
        let parent: usize = kani::any();
        kani::assume(parent < N);
        kani::assume(!w.table[parent].core);
        let taken = w.wait(parent, kani::any());
        // The assumptions leave a public app a child to wait for.
        kani::cover!(taken.is_some());
        if let Some(child) = taken {
            assert!(w.table[child].owner == w.table[parent].owner);
            assert!(w.table[child].ppid == w.table[parent].pid);
        }
    }

    // Bound: owners of up to 4 ASCII bytes, every pid on each side.
    // The one gate with no rule that is given both apps, so the statement
    // is made over the shipped gate and its own arguments: it refuses a
    // crossing between two different owners. It fails today because the
    // gate always allows. It passes on the day the gate refuses every
    // execve that changes the owner, and it fails again if a later rule
    // lets some of them through, which is then the time to restate it.
    // Only a core app's execve changes the owner today (manifest.rs
    // `exec_identity`), and that is how Home starts an app, so what the
    // gate should ask is a decision to make. This harness does not say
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
