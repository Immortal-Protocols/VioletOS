//! What an app can hold of the runtime and the phone, as one table: each
//! thing, the most of it, who the count is kept for, the error at the limit
//! and what gives it back when the app ends.
//!
//! Nothing moves here. A limit stays in the file that enforces it
//! (signal.rs, loopback.rs, tmpquota.rs, ...) and its row names that
//! constant, so the table cannot drift from the code. A row whose limit is
//! `Cap::Rule` is decided by a function of that file and not by one number.
//! A row with `Cap::None` has no limit today: the table says so, and what
//! the limit should be is still to be decided.
//!
//! One limit is asked here: `fd_number` is where a new descriptor goes, for
//! every call that adds one.
//!
//! `END` is the order in which ending an app (mod.rs `reap`) gives things
//! back, and `end_in_slot!` and `end_taken!` are that order as code.
//!
//! Nothing here reads a clock, a global or app memory, and nothing
//! allocates.
use super::{errno, lifecycle, names, signal, slots, tmpquota};

/// Descriptors a process may have open: the numbers 0 up to this.
/// (`fd_number`, which every place that adds one asks, and dup2's target.)
pub const FDS: usize = 1024;
/// Descriptors one poll looks at; the rest of a longer list is not read.
pub const POLL_SET: usize = 1024;
/// Threads a process may have: its CNode holds a fault endpoint for each
/// (mod.rs `APP_CNODE_BITS`, which is checked against this there).
pub const THREADS: usize = 254;
/// Input events waiting for a process to read them. More are dropped.
pub const EVENTS: usize = 256;
/// Bytes of a path or another short string read from an app, before its end.
pub const PATH_BYTES: usize = 4096;

/// What an app can hold.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Res {
    /// A place among the running processes (`Runtime::apps`).
    Slot,
    /// Pages of memory, and the kernel objects that map them.
    Frames,
    /// A thread of a process.
    Thread,
    /// An open descriptor.
    Fd,
    /// A pipe, a socketpair or a loopback connection (loopback.rs).
    Pipe,
    /// Bytes waiting in its pipes (they lie in the runtime's heap).
    PipeBytes,
    /// A socket of the network service (slots.rs).
    Socket,
    /// A name the resolver keeps an address for (names.rs).
    Name,
    /// A child, running or ended and not yet waited for.
    Child,
    /// A POSIX timer.
    Timer,
    /// A signal waiting in one queue.
    Pending,
    /// An input event waiting to be read.
    Event,
    /// The bytes of one path handed to a call.
    PathBytes,
    /// The strings of one execve's argv or envp.
    ArgStrings,
    /// The bytes of those strings.
    ArgBytes,
    /// The descriptors of one poll.
    PollSet,
    /// A descriptor an epoll instance watches.
    EpollEntry,
    /// Bytes it keeps in /tmp (they lie in the runtime's heap).
    TmpBytes,
    /// Files and folders it keeps in /tmp.
    TmpEntries,
    /// The calls it exposes to the Agent (app_api.rs).
    Endpoint,
    /// Bytes it keeps in /data.
    DataBytes,
    /// What the runtime's own heap holds for it, in all.
    Heap,
}

/// The most of a thing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cap {
    /// No limit today.
    None,
    /// At most this many.
    Fixed(usize),
    /// Decided by a function of the file that keeps the count (see the row).
    Rule,
}

/// Who a count is kept for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    /// One process.
    Process,
    /// An app: every process with its owner (`App::owner`).
    Owner,
    /// All apps together.
    Phone,
}

/// One thing ending an app does, in `END`'s order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum End {
    /// What it wrote into shared file mappings goes to the files.
    SharedFiles,
    /// Its GPU work is closed.
    Gpu,
    /// The calls it exposed are withdrawn.
    AppApi,
    /// Every wait is looked at again: its descriptors are about to close.
    Waits,
    /// Its parent learns its wait status.
    Parent,
    /// Its descriptors close.
    Fds,
    /// The VPN, if it held it, is released.
    Vpn,
    /// The microphone is not kept awake for it.
    Mic,
    /// Its wake lock ends.
    WakeLock,
    /// A screen share bound to it ends.
    ScreenShare,
    /// The installer's snapshot of the screen ends.
    Snapshot,
    /// The resolver forgets its names.
    Names,
    /// Its threads stop and their reply objects are deleted.
    Threads,
    /// Its address space, pages and kernel objects go back.
    Objects,
    /// Its screen surface is let go.
    Surface,
    /// Its own /tmp is deleted, and the quota's charge with it, if this
    /// was the last process of its app.
    Tmp,
}

/// What gives a thing back.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Release {
    /// Nothing is held once the call that took it has answered.
    WithCall,
    /// It is part of the `App` value and goes when that is dropped.
    WithApp,
    /// This step of ending the app.
    By(End),
    /// Ending the app does not give it back.
    Never,
}

/// One thing an app can hold. `errno` is what the call that would pass the
/// limit answers, or 0 where it answers no error number (see the row).
#[derive(Clone, Copy)]
pub struct Row {
    pub res: Res,
    pub cap: Cap,
    pub key: Key,
    pub errno: i32,
    pub release: Release,
}

const fn row(res: Res, cap: Cap, key: Key, errno: i32, release: Release) -> Row {
    Row { res, cap, key, errno, release }
}

/// Every thing an app can hold, in `Res`'s order: `TABLE[r as usize].res == r`.
pub const TABLE: [Row; 22] = [
    // `Runtime::app_limit` (lifecycle.rs `app_limit`), at most MAX_APPS:
    // fork and execve after vfork look for an empty place (syscall.rs).
    // The place is empty once `reap` has taken the App out of it.
    row(Res::Slot, Cap::Rule, Key::Phone, errno::EAGAIN, Release::WithApp),
    // The process manager's ledger, not the runtime's (memory.rs).
    row(Res::Frames, Cap::Rule, Key::Process, errno::ENOMEM, Release::By(End::Objects)),
    row(Res::Thread, Cap::Fixed(THREADS), Key::Process, errno::EAGAIN, Release::By(End::Threads)),
    // `fd_number` below, for every descriptor that is added (syscall.rs
    // `install_ref`: open, socket, pipe, dup, fcntl F_DUPFD, a descriptor
    // received over a socketpair). dup2's target past it answers EBADF and
    // F_DUPFD's lowest number past it EINVAL, as on Linux.
    row(Res::Fd, Cap::Fixed(FDS), Key::Process, errno::EMFILE, Release::By(End::Fds)),
    // loopback.rs `reserve_for`: APP_PIPES an app unless it is in front,
    // MAX_PIPES for the phone (ENFILE), with a floor kept for each app.
    // A pipe another process still holds an end of outlives the app.
    row(Res::Pipe, Cap::Rule, Key::Owner, slots::EMFILE, Release::By(End::Fds)),
    // lifecycle.rs `pipe_room`: a write past it waits, or answers EAGAIN.
    row(Res::PipeBytes, Cap::Fixed(lifecycle::APP_PIPE_HARD), Key::Owner, errno::EAGAIN, Release::By(End::Fds)),
    // slots.rs: a share of the service's sockets, a floor, APP_MAX at most.
    row(Res::Socket, Cap::Rule, Key::Owner, slots::EMFILE, Release::By(End::Fds)),
    // At the limit the resolver drops the process's oldest name (names.rs).
    row(Res::Name, Cap::Fixed(names::PER_OWNER), Key::Process, 0, Release::By(End::Names)),
    // An ended child's record stays with its parent until wait4 takes it.
    row(Res::Child, Cap::Fixed(signal::MAX_CHILDREN), Key::Process, errno::EAGAIN, Release::WithApp),
    row(Res::Timer, Cap::Fixed(signal::TIMERS_MAX), Key::Process, errno::EAGAIN, Release::WithApp),
    // Each queue, the process's and every thread's. One more is dropped.
    row(Res::Pending, Cap::Fixed(signal::PENDING_MAX), Key::Process, 0, Release::WithApp),
    // One more is dropped (for media events, the oldest is).
    row(Res::Event, Cap::Fixed(EVENTS), Key::Process, 0, Release::WithApp),
    // A longer string is not read: the call answers as for a bad address.
    row(Res::PathBytes, Cap::Fixed(PATH_BYTES), Key::Process, 0, Release::WithCall),
    // Counted after each string is read, so one more than these is read.
    row(Res::ArgStrings, Cap::Fixed(signal::ARG_STRINGS), Key::Process, errno::E2BIG, Release::WithCall),
    row(Res::ArgBytes, Cap::Fixed(signal::ARG_BYTES), Key::Process, errno::E2BIG, Release::WithCall),
    // A longer list is cut short, without an error.
    row(Res::PollSet, Cap::Fixed(POLL_SET), Key::Process, 0, Release::WithCall),
    // For each instance. An entry is added for an open descriptor and
    // there is one for each number (syscall.rs `epoll_ctl`: EBADF, EEXIST),
    // so the Fd row is this limit too and no call is refused at it.
    row(Res::EpollEntry, Cap::Fixed(FDS), Key::Process, 0, Release::By(End::Fds)),
    // tmpquota.rs. An app's own /tmp and its charge go when its last
    // process ends. A reserved dot name it wrote stays, charged to it.
    row(Res::TmpBytes, Cap::Fixed(tmpquota::BYTES), Key::Owner, tmpquota::EDQUOT, Release::By(End::Tmp)),
    row(Res::TmpEntries, Cap::Fixed(tmpquota::ENTRIES), Key::Owner, tmpquota::EDQUOT, Release::By(End::Tmp)),
    // app_api.rs: 32 processes for the phone, 16 calls each. It answers "busy".
    row(Res::Endpoint, Cap::Rule, Key::Phone, 0, Release::By(End::AppApi)),
    // The Storage service's quota, not the runtime's. Removing the app frees it.
    row(Res::DataBytes, Cap::Rule, Key::Owner, tmpquota::EDQUOT, Release::Never),
    // Nothing adds up what the heap holds for one app. When the heap runs
    // low the largest holder is closed (lifecycle.rs `heap_victim`).
    row(Res::Heap, Cap::None, Key::Owner, 0, Release::WithApp),
];

/// The steps of ending an app, in the order `reap` takes them.
pub const END: [End; 16] = [
    End::SharedFiles,
    End::Gpu,
    End::AppApi,
    End::Waits,
    End::Parent,
    End::Fds,
    End::Vpn,
    End::Mic,
    End::WakeLock,
    End::ScreenShare,
    End::Snapshot,
    End::Names,
    End::Threads,
    End::Objects,
    End::Surface,
    End::Tmp,
];

/// How many of `END` run while the App is still in its place. The rest
/// run on the App once it has been taken out.
pub const END_IN_SLOT: usize = 2;

/// `END[..END_IN_SLOT]`: one call of `$step` for each, in order. Written
/// out and not a loop, so that each call is built for the one step it
/// names and `reap` is the same code as before. The host test holds the
/// two lists to `END`. (`limits` is this file, as the caller names it.)
macro_rules! end_in_slot {
    ($step:expr) => {
        ($step)(limits::End::SharedFiles);
        ($step)(limits::End::Gpu);
    };
}
/// `END[END_IN_SLOT..]`, likewise.
macro_rules! end_taken {
    ($step:expr) => {
        ($step)(limits::End::AppApi);
        ($step)(limits::End::Waits);
        ($step)(limits::End::Parent);
        ($step)(limits::End::Fds);
        ($step)(limits::End::Vpn);
        ($step)(limits::End::Mic);
        ($step)(limits::End::WakeLock);
        ($step)(limits::End::ScreenShare);
        ($step)(limits::End::Snapshot);
        ($step)(limits::End::Names);
        ($step)(limits::End::Threads);
        ($step)(limits::End::Objects);
        ($step)(limits::End::Surface);
        ($step)(limits::End::Tmp);
    };
}
pub(crate) use {end_in_slot, end_taken};

/// Whether an app holding `held` of `res` may take `want` more: the row's
/// error if that passes a fixed limit. A row without one always may.
/// (A place that counts after it has taken asks with `want` 0.)
#[inline(always)]
pub const fn take(res: Res, held: usize, want: usize) -> Result<(), i32> {
    let row = &TABLE[res as usize];
    match row.cap {
        Cap::Fixed(n) if held.saturating_add(want) > n => Err(row.errno),
        _ => Ok(()),
    }
}

/// The number a new descriptor takes in the table `fds`: the lowest free
/// one at or above `from`, which may be the table's end or past it (the
/// caller then makes the table that long). EMFILE if that is not below
/// `FDS`: nothing is added and the table is not made longer.
pub fn fd_number<T>(fds: &[Option<T>], from: usize) -> Result<usize, i32> {
    let mut n = from;
    while n < fds.len() && fds[n].is_some() {
        n += 1;
    }
    match take(Res::Fd, n, 1) {
        Ok(()) => Ok(n),
        Err(e) => Err(e),
    }
}
