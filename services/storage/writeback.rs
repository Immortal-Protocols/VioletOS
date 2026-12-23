//! The Open Runtime's side of /data: the client of Storage's filesystem
//! server (vfs.rs, over the requests of vfsproto.rs). It is here, with no
//! IPC and no runtime in it, so that the host tests drive this very code
//! against the real server (tests/writeback_tests.rs); runtime/open/data.rs
//! supplies the window and the files.
//!
//! The runtime works on its files in memory. This loads /data from the
//! volume at start (every folder and file, any size that fits in memory)
//! and writes back what changed:
//!   - A file is sent whole as a replacement (`PUT`), a piece per pass of the
//!     runtime's loop (`PASS`), so a save never holds the runtime for long.
//!     The volume shows none of it before the last piece; then it is the new
//!     file. A folder is made, a removed name removed.
//!   - A rename is Storage's own `RENAME`: one step, with no second copy of
//!     anything (on the volume, in the quota or in memory). What was renamed
//!     and is not on the volume yet is a list in the order the app made it
//!     (`Move`), so the volume's names go through the states the app's went
//!     through: content is always under a name it had, or its present one, and
//!     what a name held is moved away before anything else is written there.
//!     A swap needs no name of ours for that: it goes by the name the app
//!     used in passing. A file written to since it was stored is stored
//!     first, under its old name (or under the new one, if there is only room
//!     for it there), and moves then.
//!   - What waits for what follows from the names alone: a request waits for
//!     the renames before it that are about the same name, or a folder above
//!     it or a name below it, and for nothing else. So a save that fails holds
//!     back only its own file's old name and who wants that name; the folder
//!     it is in goes on without it (`overtake`).
//!   - Files and folders to write go before renames, and these before names
//!     to remove, so that a copy is stored before what it was made of goes. A
//!     file that took a folder's name is written after that folder's names are
//!     removed (Storage replaces no folder that has something in it).
//!   - A file's mode and time go with it (a folder's mode too); when only
//!     they changed, they go alone (`CHMOD`).
//!   - A file is not copied to be sent: its pieces are read from the view
//!     as they go, and a file written to meanwhile starts over.
//!   - What was sent survives a power cut once it is committed: when a pass
//!     has nothing left to send, and before `sync` says yes.
//!   - A save that fails stays queued and is tried again: after an error,
//!     with growing waits; when the volume or the quota was full, only when
//!     a removal has made room, the file changed size, or a sync asks (not
//!     sent again and again for nothing). What the volume holds for that
//!     name is then not known, so the file is sent again even if it goes
//!     back to its old contents.
//!   - Storage numbers its mounts of the volume. When it had to mount again
//!     (after a device error), what was sent since the last commit is gone
//!     and requests are answered ESTALE: from then on nothing is written
//!     until the restart, and `sync` says EIO (as when the disk is lost).
//!   - Nothing is ever sent before /data was loaded whole: a volume that
//!     could not be read is not written over with what little was read. A
//!     file is read into memory sized once (no regrowth); one the runtime
//!     has no memory for is left on the volume unseen if it is an app's,
//!     and fails the load if it is the system's (a dot name).
//!   - `sync` says what happened: an error for a file that is not stored, even
//!     if there is more to send (`why_not_all`).
//!   - The background pass never waits for Storage when the port can send a
//!     request and hear its answer later (`Port::send`, `answer`): it sends
//!     one request and returns, and the pass that finds the answer finishes
//!     it, so the runtime's loop goes on serving apps while Storage writes
//!     (runtime/open/data.rs). One request is on its way at a time; `sync`
//!     and everything else first wait for it (`finish`).
//!   - An app's fsync, fdatasync or sync does not wait either (`want`): its
//!     scope goes first in the passes that follow, then a commit, and the
//!     pass that hears the commit (or a failure in scope) gives its answer
//!     (`take_answer`), which `sync` would have given. Meanwhile the runtime
//!     serves every other call. The runtime's own saves still `sync`.
use alloc::collections::BTreeSet;
use alloc::string::String;
use alloc::vec::Vec;
use core::mem::take;
use core::ops::Bound;

#[path = "vfsproto.rs"]
pub mod proto;
use proto::*;

/// The bytes of a file one request carries (56 KiB inside the 60 KiB DATA_MAX window).
pub const PIECE: usize = 56 * 1024;
/// Requests to Storage in one pass of the runtime's loop.
pub const PASS: u32 = 1;
/// Requests one fsync, fdatasync or sync may send: a megabyte of file.
pub const SYNC: u32 = 128;
/// Files up to this size are remembered as stored, to skip a save that
/// would change nothing; a larger one is sent whenever it was opened to write.
pub const KEEP: usize = 65536;
/// Passes before a failed save is tried again; doubles up to 16 times this.
const WAIT: u16 = 32;
/// Passes a change may wait for its commit while more keep coming.
const LINGER: u16 = 64;
/// Renames of one owner that may wait to be sent; with more, its next rename
/// waits for one of them.
pub const MOVES: usize = 64;
/// In a reply's status: Storage has no data volume at all (data.rs's
/// translation of an OFFLINE answer). Nothing can have been kept.
pub const ENXIO: i32 = -6;
/// The runtime has no memory for a system file of /data.
pub const ENOMEM: i32 = -12;
pub const DIR: &str = "/data";

/// Why a file is not on the volume; as a number, the errno fsync returns.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(i32)]
pub enum Why {
    /// The volume is full (as far as apps may fill it), or a folder that is
    /// not empty yet is where the file goes. ENOSPC.
    Full = -28,
    /// The file's owner is at its quota. EDQUOT.
    Quota = -122,
    /// Storage or its disk failed; the save is tried again. EIO.
    Io = -5,
    /// Not written yet: the call's allowance ran out, and nothing failed. Call
    /// again. EINTR.
    Later = -4,
}

pub struct Reply {
    pub status: i32,
    pub epoch: u32,
    pub value: u64,
    pub more: bool,
}

/// Storage, as the client reaches it.
pub trait Port {
    /// One request (`path` relative to /data) and its answer. A request
    /// that got no answer at all is `EIO`. `RENAME`'s new name is its `data`.
    fn call(&mut self, r: &Req, path: &[u8], data: &[u8]) -> Reply;
    /// The data of the last answer.
    fn data(&self) -> &[u8];
    /// Send a request and return at once: its answer comes from `answer`
    /// on a later pass. False: this port answers only at once (`call`).
    fn send(&mut self, _r: &Req, _path: &[u8], _data: &[u8]) -> bool {
        false
    }
    /// The answer to what `send` sent, once Storage has given it (None:
    /// not yet). Only after a `send` that said true.
    fn answer(&mut self) -> Option<Reply> {
        None
    }
    /// Wait for that answer.
    fn finish(&mut self) -> Reply {
        Reply { status: EIO, epoch: 0, value: 0, more: false }
    }
}

/// The files, as the client sees them. Paths are absolute ("/data/...").
/// Names the volume cannot hold (a part over 255 bytes, a path over 1024)
/// are the view's to refuse: runtime/open/fs.rs does not make them.
pub trait View {
    /// Paths written, made, removed or renamed since they were last saved.
    fn changed(&self) -> &BTreeSet<String>;
    fn set_changed(&mut self, path: &str, on: bool);
    fn contents(&self, path: &str) -> Option<&[u8]>;
    fn is_dir(&self, path: &str) -> bool;
    /// When the file was last written, in seconds (kept with it).
    fn mtime(&self, path: &str) -> u32;
    /// The mode the volume is to keep for a file or a folder, and what it
    /// kept, told at start after `loaded`.
    fn mode(&self, path: &str) -> u32 {
        if self.is_dir(path) { 0o755 } else { 0o644 }
    }
    fn loaded_mode(&mut self, _path: &str, _mode: u32) {}
    /// Has the file a mode or a time that the volume has not? (Asked of a file
    /// whose bytes it has: of any other they go along.)
    fn touched(&self, _path: &str) -> bool {
        false
    }
    fn set_touched(&mut self, _path: &str, _on: bool) {}
    /// What the volume is known to hold for the path, once the renames so far
    /// are done. None: nothing, a folder, a large file, or it is not known.
    /// (A file that is what this says is not sent, so it is never kept longer
    /// than it is so.)
    fn stored(&self, path: &str) -> Option<&[u8]>;
    fn set_stored(&mut self, path: &str, data: Option<Vec<u8>>);
    /// The names under /data whose file or folder was removed since this was
    /// last asked. (Another may have been made there meanwhile.)
    fn unlinked(&mut self) -> BTreeSet<String>;
    /// May `from` take the name `to`? If not, what the program is told.
    fn may_rename(&self, from: &str, to: &str) -> Result<(), i32>;
    /// Do so, a folder with all that is in it. Between two names under /data
    /// what is `stored` moves along, and `changed` is left to the caller; a
    /// name that comes to /data or leaves it is put into `changed` here.
    fn rename(&mut self, from: &str, to: &str);
    /// At start: a folder or a file as the volume has it.
    fn loaded(&mut self, path: &str, file: Option<Vec<u8>>, mtime: u32);
    /// At start (lazy load): a large app file whose bytes stay on Storage until read.
    fn loaded_remote(&mut self, _path: &str, _size: u64, _mtime: u32) {}
    /// Are the file's bytes on the volume only? Then `contents` is not what is
    /// in it, and it is never sent.
    fn away(&self, _path: &str) -> bool {
        false
    }
    /// After commit: release a cleanly saved large file's RAM buffer back to the heap.
    fn evict_clean(&mut self, _path: &str) {}
}

/// The volume key (vfsproto.rs UNLOCK, SETPIN; mount.rs answers): the
/// state and what the lock screen needs, and for CLOSED Storage's reason.
/// `data` starts with ENTROPY random bytes. `Err`: the request's status
/// (`ENXIO`: Storage has no disk at all, nothing is kept).
pub fn key_call(port: &mut dyn Port, op: u32, data: &[u8]) -> Result<(KeyInfo, Vec<u8>), i32> {
    let r = Req { op, ..Req::default() };
    let a = port.call(&r, b"", data);
    if a.status != 0 {
        return Err(a.status);
    }
    let reply = port.data();
    let info = KeyInfo::decode(a.value, reply);
    Ok((info, reply.get(KEYINFO..).unwrap_or(&[]).to_vec()))
}

/// The name under /data, if the path is one the volume keeps. Pieces of a
/// full-system update (runtime/open/update.rs `staging`) are not: each is
/// replaced by the next within the second, is worth nothing after a restart,
/// and would take the app's quota and wear the disk.
pub fn key(path: &str) -> Option<&str> {
    let name = path.strip_prefix("/data/")?;
    (!name.is_empty() && !name.ends_with(".ota-staging")).then_some(name)
}

/// The path as Storage wants it: without "/data/".
fn rel(path: &str) -> &[u8] {
    path.as_bytes().get(DIR.len() + 1..).unwrap_or(&[])
}

/// An empty buffer that holds `size` bytes, if there is the memory: sized
/// once, so that loading a file never needs two copies of it at a time.
fn room(size: u64) -> Option<Vec<u8>> {
    if size == 0 || size > isize::MAX as u64 {
        return (size == 0).then(Vec::new);
    }
    // SAFETY: a size of 1 to isize::MAX with alignment 1 is a valid layout,
    // and `p` is that many bytes from the global allocator, as Vec's own.
    let p = unsafe { alloc::alloc::alloc(core::alloc::Layout::from_size_align_unchecked(size as usize, 1)) };
    (!p.is_null()).then(|| unsafe { Vec::from_raw_parts(p, 0, size as usize) })
}

struct Stage {
    /// The file, by its present name.
    path: String,
    /// The name it is stored under (a file whose rename is still to be sent: `Move::first`).
    to: String,
    at: usize,
    time: u32,
}
impl Stage {
    fn touches(&self, path: &str) -> bool {
        related(&self.path, path) || related(&self.to, path)
    }
}
/// A rename the volume has not seen yet (`Saver::moves`).
struct Move {
    from: String,
    /// Empty: nobody wants what is under `from` any more, it is removed.
    to: String,
    /// Names to remove first, the last one first: what the volume still has
    /// of a removed folder under `to` (or under `from`, if that is to go).
    clear: Vec<String>,
    /// The file was written to since it was stored: its present name. It is
    /// stored before it moves.
    first: Option<String>,
    /// The volume has an older version of that file under `from`, or the folder.
    /// If that is not known it is asked: a new folder may be in the place of a
    /// removed file, which is not to get the folder's next name.
    there: bool,
    /// Store it under `to`: there was no room for it beside what is there.
    over: bool,
    /// It is a folder.
    dir: bool,
    bad: Option<Bad>,
}
impl Move {
    /// What the volume has under `from` is to be removed.
    fn gone(from: String) -> Move {
        Move { from, to: String::new(), clear: Vec::new(), first: None, there: true, over: false, dir: false, bad: None }
    }
    /// Is the rename about `path`, a folder above it or a name below it?
    fn touches(&self, path: &str) -> bool {
        related(&self.from, path) || related(&self.to, path)
    }
    fn meets(&self, other: &Move) -> bool {
        self.touches(&other.from) || self.touches(&other.to)
    }
    /// Did it fail, and is it not time yet to try again?
    fn waits(&self, v: &dyn View) -> bool {
        self.bad.is_some_and(|b| b.waits(self.first.as_ref().map_or(0, |p| size(v, p))))
    }
    /// It may be done: only its answer said that it failed.
    fn unsure(&self) -> bool {
        self.first.is_none() && self.bad.is_some_and(|b| b.why == Why::Io)
    }
}
/// The parts of a `Move`.
#[derive(Clone, Copy)]
enum Step {
    /// Is there an older version of the file, or the folder?
    Look,
    /// The last name of `clear`.
    Clear,
    /// The rename, or the removal of `from`.
    Go,
}
/// What to send next.
enum Next {
    /// A changed name: a folder or a file to write, or a name to remove.
    Name(String),
    Move(usize),
}
/// What to do with the answer to a request (`Saver::land`).
enum Then {
    Dir(String),
    /// The mode and the time of a file.
    Attr(String),
    Gone(String),
    /// A piece of `stage` up to `end`; `keep`: what the file is once it is the last.
    Piece { st: Stage, end: usize, last: bool, keep: Option<Vec<u8>> },
    /// A step of the first `Move` with these names.
    Moved { from: String, to: String, step: Step },
    Commit,
}
struct Flight {
    op: u32,
    then: Then,
}
impl Flight {
    /// Is the request about `path`, a folder above it or a name below it?
    fn touches(&self, path: &str) -> bool {
        match &self.then {
            Then::Dir(p) | Then::Attr(p) | Then::Gone(p) => related(p, path),
            Then::Piece { st, .. } => st.touches(path),
            Then::Moved { from, to, .. } => related(from, path) || related(to, path),
            Then::Commit => false,
        }
    }
    fn moves(&self, m: &Move) -> bool {
        matches!(&self.then, Then::Moved { from, to, .. } if *from == m.from && *to == m.to)
    }
}
/// An fsync, fdatasync or sync waiting for its scope (`want`).
struct Want {
    id: u32,
    scope: Option<String>,
    /// Requests sent while it was first.
    used: u32,
}
/// What a want is answered: `sync`'s result and the requests it took.
pub type Synced = (Result<(), Why>, u32);
/// Answers kept for the runtime to take (one per waiting call; a call
/// whose thread is gone leaves one, and the oldest go first).
const ANSWERS: usize = 32;
/// A request that failed and will be tried again.
#[derive(Clone, Copy)]
struct Bad {
    why: Why,
    tries: u8,
    /// Passes left before the next try.
    wait: u16,
    /// The file's size then (a full volume or quota: tried again when it changes).
    size: usize,
}
impl Bad {
    fn new(e: i32, before: Option<Bad>, size: usize) -> Bad {
        let tries = before.map_or(0, |b| b.tries);
        let (why, wait) = match e {
            ENOSPC | ENOTEMPTY => (Why::Full, u16::MAX),
            EDQUOT => (Why::Quota, u16::MAX),
            _ => (Why::Io, WAIT << tries.min(4)),
        };
        Bad { why, tries: tries.saturating_add(1), wait, size }
    }
    fn waits(&self, size: usize) -> bool {
        self.wait > 0 && (self.why == Why::Io || self.size == size)
    }
}

pub struct Saver {
    /// The replacement in progress: Storage has the first `at` bytes.
    stage: Option<Stage>,
    /// Renames still to be sent, in the order they were made. The volume
    /// with these done, and then `changed`, is what the files are now.
    moves: Vec<Move>,
    /// One was made since a pass found nothing to send.
    renamed: bool,
    /// Names that are not stored as they are now, and why.
    bad: Vec<(String, Bad)>,
    epoch: u32,
    /// /data was loaded whole and Storage has not lost what was sent: only
    /// then is anything sent.
    ready: bool,
    /// Something was sent since the last commit.
    dirty: bool,
    /// Passes since something was sent that is not committed yet.
    age: u16,
    /// The request on its way (the background pass with a port that sends).
    flight: Option<Flight>,
    /// Syncs waiting, the first being served.
    wants: Vec<Want>,
    answers: Vec<(u32, Synced)>,
    /// Large files (> KEEP) written to Storage, ready to evict from RAM once committed.
    evict_on_commit: Vec<String>,
}

fn within(path: &str, scope: Option<&str>) -> bool {
    match scope {
        None => true,
        Some(s) => path == s || (path.starts_with(s) && path.as_bytes().get(s.len()) == Some(&b'/')),
    }
}
/// Is one of them the other, or a folder it is in? (Nothing is related to "".)
fn related(a: &str, b: &str) -> bool {
    !a.is_empty() && !b.is_empty() && (within(a, Some(b)) || within(b, Some(a)))
}
/// `path` after `from`, which it is or is in, got the name `to`.
fn moved(path: &str, from: &str, to: &str) -> String {
    let mut s = String::from(to);
    s.push_str(&path[from.len()..]);
    s
}
fn there(v: &dyn View, path: &str) -> bool {
    v.is_dir(path) || v.contents(path).is_some()
}
/// A request is about to put something under `path` (`FORCE`): Storage makes
/// the folders above it that are missing, and removes a file where one belongs.
/// (`mkdir`: `path` is a folder too.) It may do that and then fail, so what was
/// stored under those names is unknown whatever it answers.
fn makes_folders(v: &mut dyn View, path: &str, mkdir: bool) {
    for (at, _) in path.match_indices('/').filter(|s| s.0 > DIR.len()) {
        v.set_stored(&path[..at], None);
    }
    if mkdir {
        v.set_stored(path, None);
    }
}
/// What the volume has under `path` is to be removed, if nothing has that name.
/// (What has it came by a rename that is still to be sent, or is `changed`.)
fn goes(v: &mut dyn View, path: &str) {
    if !there(v, path) {
        v.set_changed(path, true);
    }
}
/// The volume has the file's mode and time as they were sent, unless they
/// changed again since, or it refused them.
fn sent_attr(v: &mut dyn View, path: &str, ok: bool) {
    if ok && !v.changed().contains(path) {
        v.set_touched(path, false);
    }
}
fn size(v: &dyn View, path: &str) -> usize {
    v.contents(path).map_or(0, <[u8]>::len)
}
/// The changed names in `path`: when that is a file now, what is still to be
/// removed of the folder that had its name.
fn left_in<'a>(v: &'a dyn View, path: &'a str) -> impl Iterator<Item = &'a String> {
    let after = v.changed().range::<str, _>((Bound::Excluded(path), Bound::Unbounded));
    after.take_while(move |p| p.starts_with(path)).filter(move |p| within(p, Some(path)))
}

impl Saver {
    pub const fn new() -> Self {
        Saver { stage: None, moves: Vec::new(), renamed: false, bad: Vec::new(), epoch: 0, ready: false, dirty: false, age: 0, flight: None, wants: Vec::new(), answers: Vec::new(), evict_on_commit: Vec::new() }
    }
    /// Is something on its way to Storage? (The loop should come round soon.)
    pub fn busy(&self) -> bool {
        self.flight.is_some() || !self.wants.is_empty() || (self.ready && (self.stage.is_some() || self.dirty || self.renamed))
    }
    /// A sync waits for its answer (`want`): every pass should run now.
    pub fn wanted(&self) -> bool {
        !self.wants.is_empty()
    }

    /// fsync, fdatasync or sync of `scope` (as `sync`), answered later:
    /// `Some` is the answer now (nothing to wait for, or /data is not
    /// written back), `None` that `take_answer(id)` will have it after some
    /// pass. A failed save in scope is tried at once, as `sync` does.
    pub fn want(&mut self, v: &mut dyn View, id: u32, scope: Option<&str>) -> Option<Synced> {
        if !self.ready {
            return Some((Err(Why::Io), 0));
        }
        self.try_now(scope);
        if self.flight.is_none() && !self.dirty && !self.pending(v, scope) {
            return Some((Ok(()), 0));
        }
        self.wants.push(Want { id, scope: scope.map(String::from), used: 0 });
        None
    }
    /// The answer to want `id`, once a pass gave it.
    pub fn take_answer(&mut self, id: u32) -> Option<Synced> {
        let at = self.answers.iter().position(|a| a.0 == id)?;
        Some(self.answers.remove(at).1)
    }
    fn give(&mut self, at: usize, r: Result<(), Why>) {
        let w = self.wants.remove(at);
        if self.answers.len() >= ANSWERS {
            let _ = self.answers.remove(0);
        }
        self.answers.push((w.id, (r, w.used)));
    }
    /// Synced every want whose scope is on the volume and committed, or
    /// that cannot be: nothing more can be sent for it now, or /data is no
    /// longer written back.
    fn settle_wants(&mut self, v: &dyn View) {
        let mut at = 0;
        while at < self.wants.len() {
            let scope = self.wants[at].scope.as_deref();
            let r = match self.pending(v, scope) {
                _ if !self.ready => Some(Err(Why::Io)),
                false if self.flight.is_none() && !self.dirty => Some(Ok(())),
                true if self.stage.is_none() && self.pick(v, scope).is_none() => Some(Err(self.why(scope))),
                _ if self.wants[at].used >= SYNC => Some(Err(self.why_not_all(scope))),
                _ => None,
            };
            match r {
                Some(r) => self.give(at, r),
                None => at += 1,
            }
        }
    }
    /// The pass while a sync waits: its scope first (the first want's),
    /// then the commit, without waiting for Storage when the port can send.
    fn pass_wanted(&mut self, v: &mut dyn View, port: &mut dyn Port) -> u32 {
        let scope = self.wants[0].scope.clone();
        // With its requests used up it hears what failed, as from `sync`: some
        // name may always be due again. It goes on if nothing failed (a large
        // file), or while removals may still make the room there was not.
        if self.wants[0].used >= SYNC {
            let why = self.why_not_all(scope.as_deref());
            let more_room = why != Why::Io && v.changed().iter().any(|p| self.ready_for(v, p, true));
            if why != Why::Later && !more_room {
                self.give(0, Err(why));
                return 0;
            }
        }
        self.make_way(v, scope.as_deref());
        let mut used = self.run_sending(v, port, PASS, scope.as_deref(), true);
        self.wants[0].used += used;
        if self.flight.is_some() {
            return used;
        }
        self.settle_wants(v);
        // Its scope is all sent: the commit. (If Storage will not commit, what
        // was sent may not survive a cut, and `land` says so.)
        if self.dirty && self.wants.first().is_some_and(|w| !self.pending(v, w.scope.as_deref())) {
            self.wants[0].used += 1;
            self.commit(v, port, true, &mut used);
        }
        used
    }
    /// A request is on its way to Storage (`Port::send`).
    pub fn waiting(&self) -> bool {
        self.flight.is_some()
    }
    /// Is what changes written back? (/data was loaded whole, Storage is well.)
    pub fn ready(&self) -> bool {
        self.ready
    }

    /// At start: put every folder and file of the volume into the view;
    /// returns how many files. The caller clears the view's `changed`
    /// afterwards. An error is a request's status: `ENXIO` when Storage has
    /// no data volume at all (nothing was ever kept, nothing will be); any
    /// other means the volume is there and could not be read whole. Either
    /// way nothing is written this run.
    pub fn load(&mut self, v: &mut dyn View, port: &mut dyn Port) -> Result<usize, i32> {
        self.load_inner(v, port, false)
    }
    /// Metadata-only load for large app files (> KEEP = 64 KiB): keeps boot
    /// fast and RAM lean so apps can store gigabytes on VioletFS eMMC.
    pub fn load_lazy(&mut self, v: &mut dyn View, port: &mut dyn Port) -> Result<usize, i32> {
        self.load_inner(v, port, true)
    }
    fn load_inner(&mut self, v: &mut dyn View, port: &mut dyn Port, lazy: bool) -> Result<usize, i32> {
        self.ready = false;
        self.epoch = 0;
        self.evict_on_commit.clear();
        self.moves.clear();
        self.ask(port, HELLO, 0, 0, 0, DIR, &[], &mut 0)?;
        let mut dirs = alloc::vec![String::from(DIR)];
        let mut files = 0;
        while let Some(dir) = dirs.pop() {
            let mut cookie = 0;
            loop {
                let r = self.ask(port, LIST, 0, cookie, 0, &dir, &[], &mut 0)?;
                // The window is used again for each file read below.
                let page = port.data().to_vec();
                let mut at = 0;
                while let Some((e, to)) = entry(&page, at) {
                    at = to;
                    // A name that is not text was not made by this client.
                    let Ok(name) = core::str::from_utf8(e.name) else { continue };
                    let mut path = dir.clone();
                    path.push('/');
                    path.push_str(name);
                    if e.mode & 0xf000 == 0x4000 {
                        v.loaded(&path, None, e.mtime);
                        v.loaded_mode(&path, e.mode & 0xfff);
                        dirs.push(path);
                        continue;
                    }
                    let is_sys = dir == DIR && name.starts_with('.');
                    if lazy && !is_sys && e.size > KEEP as u64 {
                        v.loaded_remote(&path, e.size, e.mtime);
                        v.loaded_mode(&path, e.mode & 0xfff);
                        files += 1;
                        continue;
                    }
                    let Some(mut data) = room(e.size) else {
                        if is_sys {
                            return Err(ENOMEM);
                        }
                        continue;
                    };
                    while (data.len() as u64) < e.size {
                        // Kept short would be worse than not there (a passcode record).
                        if self.ask(port, READ, 0, data.len() as u64, 0, &path, &[], &mut 0)?.value == 0 {
                            return Err(EIO);
                        }
                        data.extend_from_slice(port.data());
                    }
                    if data.len() <= KEEP {
                        v.set_stored(&path, Some(data.clone()));
                    }
                    v.loaded(&path, Some(data), e.mtime);
                    v.loaded_mode(&path, e.mode & 0xfff);
                    files += 1;
                }
                if !r.more {
                    break;
                }
                cookie = r.value;
            }
        }
        self.ready = true;
        self.dirty = false;
        Ok(files)
    }

    /// Stream one chunk (up to `DATA_MAX` = 60 KiB) of a disk-backed file directly from Storage.
    pub fn read_chunk(&mut self, v: &mut dyn View, port: &mut dyn Port, path: &str, offset: u64, max_len: usize) -> Result<Vec<u8>, i32> {
        self.settle(v, port);
        if !self.ready {
            return Err(EIO);
        }
        // The name the volume has it under, while renames are still to be sent,
        // or the next one if that rename may be done.
        let mut names = alloc::vec![(String::from(path), false)];
        for m in self.moves.iter().rev() {
            let name = &names[names.len() - 1].0;
            if !m.to.is_empty() && within(name, Some(&m.to)) {
                names.push((moved(name, &m.to, &m.from), m.unsure()));
            }
        }
        let want = max_len.min(DATA_MAX) as u32;
        while let Some((name, unsure)) = names.pop() {
            match self.ask(port, READ, 0, offset, want, &name, &[], &mut 0) {
                Err(ENOENT | ENOTDIR) if unsure => {}
                r => return r.map(|_| port.data().to_vec()),
            }
        }
        Err(EIO)
    }

    /// `from` takes the name `to`: at once in the files, and in its turn on the
    /// volume. Refused with nothing changed: what the files refuse, a folder
    /// that would change its owner (EXDEV, as Storage's `RENAME` has it), and
    /// one more than `MOVES` renames while none of the owner's can be done.
    pub fn rename(&mut self, v: &mut dyn View, port: &mut dyn Port, from: &str, to: &str) -> Result<(), i32> {
        v.may_rename(from, to)?;
        if from == to {
            return Ok(());
        }
        let ours = |p: &str| within(p, Some(DIR)) && p != DIR;
        if !self.ready || !ours(from) || !ours(to) {
            v.rename(from, to);
            return Ok(());
        }
        let dir = v.is_dir(from);
        if dir && (key(from).is_none() || key(to).is_none() || owner_key(rel(from)) != owner_key(rel(to))) {
            return Err(EXDEV);
        }
        while self.ready && self.push(v, port, from)? {}
        // What is on its way for these names is heard first, or starts over.
        let gone = v.unlinked();
        if self.flight.as_ref().is_some_and(|f| !gone.is_empty() || f.touches(from) || f.touches(to)) {
            self.settle(v, port);
        }
        if self.stage.as_ref().is_some_and(|st| st.touches(from) || st.touches(to)) {
            self.unstage(v);
        }
        self.unlinked(v, gone);
        // What had the name `to` is replaced, and below it there is nothing now.
        self.dead(v, to);
        let clear: Vec<String> = left_in(v, to).cloned().collect();
        for p in clear.iter().map(String::as_str).chain([to]) {
            v.set_changed(p, false);
        }
        let dirty = v.changed().contains(from);
        let first = self.moves.iter().any(|m| m.first.as_deref() == Some(from));
        // Has the volume (once the renames so far are done) nothing of it
        // under `from`? Then there is nothing to move: it is only written.
        let left = !dir && left_in(v, from).next().is_some();
        let new = key(from).is_none() || (dirty && !first && (left || self.vacated(from)));
        if key(to).is_none() {
            self.dead(v, from);
            self.evict_on_commit.retain(|p| p != from); // its bytes are only here now
        }
        let mut names: Vec<String> = if dir { left_in(v, from).cloned().collect() } else { Vec::new() };
        if dirty {
            names.push(String::from(from));
        }
        let stored = v.stored(from).is_some();
        if left {
            // What is still to be removed of a folder that had the file's name does not move with it.
            for p in left_in(v, from).cloned().collect::<Vec<_>>() {
                v.set_stored(&p, None);
            }
        }
        if dir {
            v.set_stored(from, None); // of a removed file that had its name
        }
        v.rename(from, to);
        for p in &names {
            v.set_changed(p, false);
            v.set_changed(&moved(p, from, to), true);
        }
        self.follow(from, to, dir);
        if new || key(to).is_none() {
            for p in &clear {
                v.set_changed(p, true);
            }
            if left || key(to).is_none() {
                v.set_changed(from, true);
            }
            if !dir {
                v.set_changed(to, true);
                v.set_stored(to, None);
            }
            return Ok(());
        }
        let first = (dirty && !dir && !first).then(|| String::from(to));
        self.log(v, Move { from: String::from(from), to: String::from(to), clear, first, there: if dir { !dirty } else { stored }, over: false, dir, bad: None });
        Ok(())
    }
    /// Has the volume nothing under `path` once the renames so far are done?
    fn vacated(&self, path: &str) -> bool {
        let mut gone = false;
        for m in &self.moves {
            gone = (gone || within(path, Some(&m.from))) && !related(path, &m.to);
        }
        gone
    }
    /// Put a rename into the list, before all that it has nothing to do with.
    /// What is moved again before the volume saw the first rename moves once:
    /// the name between is nobody's.
    fn log(&mut self, v: &mut dyn View, mut new: Move) {
        let mut at = self.moves.len();
        while at > 0 {
            at -= 1;
            let m = &self.moves[at];
            let sent = self.flight.as_ref().is_some_and(|f| f.moves(m));
            if m.to == new.from && !sent && !m.unsure() && (m.from == new.to || !related(&m.from, &new.to)) {
                let m = self.moves.remove(at);
                // What the volume has there still goes: before the next one
                // that is to be there, or when it can.
                goes(v, &m.to);
                for p in m.clear {
                    match self.moves[at..].iter_mut().find(|m| !m.to.is_empty() && within(&p, Some(&m.to))) {
                        Some(m) => m.clear.insert(m.clear.partition_point(|q| *q < p), p),
                        None => goes(v, &p),
                    }
                }
                if m.from == new.to {
                    return; // back under its first name
                }
                new.there = m.there || (m.first.is_none() && !m.dir);
                new.first = m.first.or(new.first);
                new.from = m.from;
                continue;
            }
            if m.meets(&new) {
                at += 1;
                break;
            }
        }
        self.moves.insert(at, new);
        self.renamed = true;
    }
    /// A file in a folder that cannot be stored does not hold the folder back
    /// (nor who wants its name): the folder's rename goes before that file's,
    /// which is then about names in the folder's new name. Did one go before
    /// others now?
    fn overtake(&mut self, v: &dyn View) -> bool {
        // Those that cannot go now, and those that wait for them.
        let mut stuck: Vec<bool> = Vec::new();
        for i in 0..self.moves.len() {
            let m = &self.moves[i];
            let inside = |p: &str| p != m.from && within(p, Some(&m.from));
            let apart = |p: &str| inside(p) || !(related(p, &m.from) || related(p, &m.to));
            let mut met = (0..i).filter(|&k| self.moves[k].meets(m));
            let first = met.next();
            let past = |k: usize| stuck[k] && apart(&self.moves[k].from) && apart(&self.moves[k].to);
            let goes = m.dir && !m.to.is_empty() && first.is_some_and(past) && met.all(past);
            stuck.push(!goes && (m.waits(v) || (0..i).any(|k| stuck[k] && self.moves[k].meets(m))));
            let Some(at) = first.filter(|_| goes) else { continue };
            let m = self.moves.remove(i);
            for e in &mut self.moves[at..i] {
                for p in [&mut e.from, &mut e.to].into_iter().chain(&mut e.clear) {
                    if p.len() > m.from.len() && within(p, Some(&m.from)) {
                        *p = moved(p, &m.from, &m.to);
                    }
                }
            }
            self.moves.insert(at, m);
            return true;
        }
        false
    }
    /// What is kept by present names, after `from` became `to`. In a folder
    /// (`dir`) all moves along; below a file's name is only what is still to be
    /// removed of a folder that had it, and that stays.
    fn follow(&mut self, from: &str, to: &str, dir: bool) {
        let along = |p: &str| if dir { within(p, Some(from)) } else { p == from };
        self.bad.retain(|b| !within(&b.0, Some(to)));
        self.evict_on_commit.retain(|p| !within(p, Some(to)));
        let first = self.moves.iter_mut().filter_map(|m| m.first.as_mut());
        let bad = self.bad.iter_mut().filter(|b| along(&b.0)).map(|b| {
            b.1.wait = 0; // another request now: it may well go
            &mut b.0
        });
        let scopes = self.wants.iter_mut().filter_map(|w| w.scope.as_mut());
        for p in first.chain(bad).chain(scopes).chain(&mut self.evict_on_commit) {
            if along(p) {
                *p = moved(p, from, to);
            }
        }
    }
    /// The file or folder `name` was removed or replaced: nothing of it has to
    /// be stored, and if a rename was only to bring it there, it goes where it is.
    fn dead(&mut self, v: &mut dyn View, name: &str) {
        for i in (0..self.moves.len()).rev() {
            let first = self.moves[i].first.as_deref() == Some(name);
            if self.moves[i].to != name || self.moves[i].unsure() || self.moves[i + 1..].iter().any(|m| m.touches(name)) {
                if first {
                    // The renames after it have nothing to move. What the volume has
                    // under `from` may be another file, removed before: it goes there.
                    let from = self.moves[i].from.clone();
                    self.never_stored(v, i);
                    self.moves.insert(i, Move::gone(from));
                }
                continue;
            }
            if first {
                (self.moves[i].first, self.moves[i].bad) = (None, None);
            }
            // What was removed of a folder is still in it where it is.
            let below: Vec<String> = left_in(v, name).cloned().collect();
            // So nothing of it comes to `name`: the same bytes there are new.
            for p in below.iter().map(String::as_str).chain([name]) {
                v.set_stored(p, None);
            }
            let m = &mut self.moves[i];
            for p in take(&mut m.clear) {
                goes(v, &p);
            }
            for p in below {
                m.clear.push(moved(&p, name, &m.from));
            }
            m.to.clear();
            v.set_changed(name, true);
        }
    }
    /// The files removed since the last look (the last first: what was in a
    /// folder before the folder). Only with nothing on its way.
    fn unlinked(&mut self, v: &mut dyn View, names: BTreeSet<String>) {
        for name in names.iter().rev() {
            self.dead(v, name);
        }
    }
    /// The volume never had what `moves[i]` was to move: a file or a folder
    /// that is only written, where it is now.
    fn never_stored(&mut self, v: &mut dyn View, i: usize) {
        if let Some(now) = self.moves[i].first.take() {
            v.set_stored(&now, None);
        }
        // So nothing comes to `to`, and what is there goes.
        if self.moves[i + 1..].iter().any(|m| m.touches(&self.moves[i].to)) {
            let m = &mut self.moves[i];
            (m.from, m.bad) = (take(&mut m.to), None);
        } else {
            let m = self.moves.remove(i);
            v.set_stored(&m.to, None);
            for p in m.clear.iter().chain([&m.to]) {
                v.set_changed(p, true);
            }
        }
    }
    /// Has the owner of `path` as many renames waiting as it may? Then one
    /// request for them, waited for.
    fn push(&mut self, v: &mut dyn View, port: &mut dyn Port, path: &str) -> Result<bool, i32> {
        let mine = |m: &&Move| owner_key(rel(&m.from)) == owner_key(rel(path));
        if self.moves.iter().filter(mine).count() < MOVES {
            return Ok(false);
        }
        self.settle(v, port);
        let gone = v.unlinked();
        self.unlinked(v, gone);
        let names: Vec<String> = self.moves.iter().filter(mine).map(|m| m.from.clone()).collect();
        for from in names {
            self.make_way(v, Some(&from));
            if self.run(v, port, 1, Some(&from)) > 0 {
                return Ok(true);
            }
        }
        Err(self.moves.iter().filter(mine).find_map(|m| m.bad).map_or(EIO, |b| b.why as i32))
    }

    /// One pass of the runtime's loop: at most `PASS` requests, and a commit
    /// when due.
    pub fn pass(&mut self, v: &mut dyn View, port: &mut dyn Port) -> u32 {
        // A request on its way: nothing more until Storage has answered it.
        if let Some(f) = self.flight.take() {
            match port.answer() {
                None => {
                    self.flight = Some(f);
                    return 0;
                }
                Some(r) => self.land(v, f, r),
            }
        }
        for b in self.bad.iter_mut().map(|b| &mut b.1).chain(self.moves.iter_mut().filter_map(|m| m.bad.as_mut())) {
            b.wait = b.wait.saturating_sub(1);
        }
        let gone = v.unlinked();
        self.unlinked(v, gone);
        if !self.wants.is_empty() {
            return self.pass_wanted(v, port);
        }
        let mut used = self.run_sending(v, port, PASS, None, true);
        self.renamed &= used > 0;
        if self.flight.is_some() {
            return used;
        }
        self.age = if self.dirty { self.age.saturating_add(1) } else { 0 };
        // Between files, not in the middle of one: when nothing is left to
        // send, or `LINGER` passes after the first change not committed.
        if self.dirty && self.ready && self.stage.is_none() && (self.age >= LINGER || (v.changed().is_empty() && self.moves.is_empty())) {
            self.commit(v, port, true, &mut used);
        }
        used
    }
    /// The answer to a request, given at once or passes later.
    fn land(&mut self, v: &mut dyn View, f: Flight, r: Reply) {
        let e = self.answered(f.op, r).err();
        // Nothing under that name (or a file where its folder was to be).
        let none = matches!(e, Some(ENOENT | ENOTDIR));
        match f.then {
            Then::Dir(path) => self.done(v, path, e),
            Then::Attr(path) => {
                sent_attr(v, &path, e.is_none());
                self.done(v, path, e);
            }
            Then::Gone(path) => {
                if e.is_none() || none {
                    // Not there, after an error: that one did it.
                    self.dirty |= e.is_some() && self.bad(&path).is_some();
                    v.set_stored(&path, None);
                    self.room();
                    self.done(v, path, None);
                } else {
                    self.done(v, path, e);
                }
            }
            Then::Piece { mut st, end, last, keep } => {
                if e.is_none() && !last {
                    st.at = end;
                    self.stage = Some(st);
                    return;
                }
                if e.is_none() {
                    if keep.is_none() {
                        self.evict_on_commit.push(st.path.clone());
                    }
                    v.set_stored(&st.path, keep);
                    sent_attr(v, &st.path, true);
                    self.forget(&st.path);
                }
                let Some(m) = self.moves.iter_mut().find(|m| m.first.as_ref() == Some(&st.path)) else {
                    return self.done(v, st.path, e);
                };
                match e {
                    None => {
                        (m.first, m.bad) = (None, None);
                        if m.over {
                            m.to.clear(); // it is there: the older version goes
                        }
                    }
                    Some(ESTALE) => v.set_changed(&st.path, true),
                    Some(e) => {
                        v.set_changed(&st.path, true);
                        let bad = Bad::new(e, m.bad, size(v, &st.path));
                        if bad.why == Why::Io {
                            v.set_stored(&st.path, None);
                        }
                        // No room under its old name: there may be under the new one.
                        m.bad = (bad.why == Why::Io || m.over).then_some(bad);
                        m.over = bad.why != Why::Io && !m.over;
                    }
                }
            }
            Then::Moved { from, to, step } => {
                let Some(i) = self.moves.iter().position(|m| m.from == from && m.to == to) else { return };
                let m = &mut self.moves[i];
                match (step, e) {
                    (_, Some(ESTALE)) => {}
                    (Step::Look, None) => (m.there, m.bad) = (true, None),
                    (Step::Look, _) if none => {
                        self.never_stored(v, i);
                        if e == Some(ENOTDIR) {
                            // The removed file that has the folder's old name goes, in its turn.
                            self.moves.insert(i, Move::gone(from));
                        }
                    }
                    (Step::Clear, _) if e.is_none() || none => {
                        self.dirty |= m.bad.is_some();
                        m.clear.pop();
                        m.bad = None;
                        self.room();
                    }
                    // Nothing to move: the volume never had it (a new folder),
                    // or did it move, and only the answer was lost?
                    (Step::Go, _) if none && !to.is_empty() && m.bad.is_none() => self.never_stored(v, i),
                    (Step::Go, _) if e.is_none() || none => {
                        self.dirty |= m.bad.is_some();
                        self.moves.remove(i);
                        if to.is_empty() {
                            self.room(); // a rename makes none
                        }
                    }
                    (_, e) => {
                        let len = m.first.as_ref().map_or(0, |p| size(v, p));
                        m.bad = Some(Bad::new(e.unwrap_or(EIO), m.bad, len));
                    }
                }
            }
            Then::Commit if e.is_none() => {
                self.dirty = false;
                for p in self.evict_on_commit.drain(..) {
                    v.evict_clean(&p);
                }
                self.settle_wants(v);
            }
            Then::Commit => {
                // A sync waiting on it is not durable: EIO, as `sync` says.
                for i in (0..self.wants.len()).rev() {
                    if !self.pending(v, self.wants[i].scope.as_deref()) {
                        self.give(i, Err(Why::Io));
                    }
                }
            }
        }
    }
    /// Wait for the request on its way, if there is one (`sync`, before
    /// anything else uses the port).
    pub fn settle(&mut self, v: &mut dyn View, port: &mut dyn Port) {
        if let Some(f) = self.flight.take() {
            let r = port.finish();
            self.land(v, f, r);
        }
    }
    /// Write back now what is in `scope` (a file, a folder and all under
    /// it, or everything) and commit: what fsync, fdatasync and sync wait
    /// for. At most `SYNC` requests; returns how many were sent, and `Ok`
    /// only if every file in scope is on the volume as it is now (or gone
    /// from it, if it was removed) and would survive a power cut.
    pub fn sync(&mut self, v: &mut dyn View, port: &mut dyn Port, scope: Option<&str>) -> (Result<(), Why>, u32) {
        self.settle(v, port);
        let gone = v.unlinked();
        self.unlinked(v, gone);
        // What the caller waits for is tried now, however long it had to wait.
        self.try_now(scope);
        self.make_way(v, scope);
        let mut used = self.run(v, port, SYNC, scope);
        let r = match self.pending(v, scope) {
            _ if !self.ready => Err(Why::Io),
            true if self.stage.is_none() && self.pick(v, scope).is_none() => Err(self.why(scope)),
            true => Err(self.why_not_all(scope)),
            false if self.dirty && !self.commit(v, port, false, &mut used) => Err(Why::Io),
            false => Ok(()),
        };
        (r, used)
    }
    /// Why the path is not stored as it is now, if a save found that out.
    pub fn failure(&self, path: &str) -> Option<Why> {
        let moves = self.moves.iter().filter(|m| m.to == path || m.first.as_deref() == Some(path));
        self.bad(path).or(moves.filter_map(|m| m.bad).next()).map(|b| b.why)
    }
    fn bad(&self, path: &str) -> Option<Bad> {
        self.bad.iter().find(|b| b.0 == path).map(|b| b.1)
    }
    /// What `scope` waits for that has failed.
    fn failed<'a>(&'a self, scope: Option<&'a str>) -> impl Iterator<Item = Bad> + 'a {
        let moves = self.moves.iter().zip(self.needed(scope)).filter(|m| m.1).filter_map(|m| m.0.bad);
        self.bad.iter().filter(move |b| within(&b.0, scope)).map(|b| b.1).chain(moves)
    }
    /// Why `scope` is not on the volume, when nothing can be sent for it.
    fn why(&self, scope: Option<&str>) -> Why {
        self.failed(scope).next().map_or(Why::Io, |b| b.why)
    }
    /// The same when there is more to send and the call's requests are used up.
    /// If some of them failed it is that, not `Later`: the next call would try
    /// those names again first, and with enough of them never come to an end.
    fn why_not_all(&self, scope: Option<&str>) -> Why {
        self.failed(scope).find(|b| b.wait > 0).map_or(Why::Later, |b| b.why)
    }
    /// Somebody waits for `scope`: what failed in it is tried without a wait.
    fn try_now(&mut self, scope: Option<&str>) {
        let need = self.needed(scope);
        let moves = self.moves.iter_mut().zip(need).filter(|m| m.1).filter_map(|m| m.0.bad.as_mut());
        for b in self.bad.iter_mut().filter(|b| within(&b.0, scope)).map(|b| &mut b.1).chain(moves) {
            b.wait = 0;
        }
    }
    /// There is room again: saves that found none need not wait.
    fn room(&mut self) {
        let moves = self.moves.iter_mut().filter_map(|m| m.bad.as_mut());
        for b in self.bad.iter_mut().map(|b| &mut b.1).chain(moves).filter(|b| b.why != Why::Io) {
            b.wait = 0;
        }
    }

    /// One request. `Err`: its status, when that is not 0.
    fn ask(&mut self, port: &mut dyn Port, op: u32, flags: u32, offset: u64, time: u32, path: &str, data: &[u8], used: &mut u32) -> Result<Reply, i32> {
        *used += 1;
        let r = port.call(&self.req(op, flags, offset, time), rel(path), data);
        self.answered(op, r)
    }
    fn req(&self, op: u32, flags: u32, offset: u64, time: u32) -> Req {
        // `mode`: a file's or folder's permission bits (`of_mode`); for READ, how much.
        let mode = match op {
            READ => if time != 0 { time.min(DATA_MAX as u32) } else { DATA_MAX as u32 },
            MKDIR => 0o755,
            _ => 0o644,
        };
        Req { op, flags, offset, len: 0, mode, time, epoch: self.epoch }
    }
    /// A request, handed over if `sending` and the port can: the pass ends there,
    /// and a later one hears its answer. Else the answer, for `land`.
    fn request(&mut self, port: &mut dyn Port, sending: bool, r: Req, path: &str, data: &[u8], then: Then, used: &mut u32) -> Option<(Flight, Reply)> {
        *used += 1;
        let f = Flight { op: r.op, then };
        if sending && port.send(&r, rel(path), data) {
            self.flight = Some(f);
            return None;
        }
        Some((f, port.call(&r, rel(path), data)))
    }
    /// An answer to request `op`: `Err` its status, when that is not 0.
    fn answered(&mut self, op: u32, r: Reply) -> Result<Reply, i32> {
        if op == HELLO {
            self.epoch = r.epoch;
        }
        match r.status {
            0 => {
                self.dirty |= op >= PUT && !matches!(op, COMMIT | STAT);
                Ok(r)
            }
            e => {
                // ESTALE: Storage mounted the volume again. It is as it was
                // at some earlier commit, and what was sent since is not there.
                self.ready &= e != ESTALE;
                Err(e)
            }
        }
    }
    /// Make what was sent survive a power cut. True if it does now.
    fn commit(&mut self, v: &mut dyn View, port: &mut dyn Port, sending: bool, used: &mut u32) -> bool {
        let Some((f, r)) = self.request(port, sending, self.req(COMMIT, 0, 0, 0), DIR, &[], Then::Commit, used) else { return false };
        self.land(v, f, r);
        !self.dirty
    }

    fn pending(&self, v: &dyn View, scope: Option<&str>) -> bool {
        let staged = self.stage.iter().any(|st| within(&st.path, scope));
        staged || v.changed().iter().any(|p| within(p, scope)) || self.moves.iter().any(|m| scope.is_none_or(|s| m.touches(s)))
    }
    /// The replacement in progress starts over later: nothing of it shows on
    /// the volume, the file there is as it was.
    fn unstage(&mut self, v: &mut dyn View) {
        if let Some(st) = self.stage.take() {
            v.set_changed(&st.path, true);
        }
    }
    /// The same if nobody waits for that file while there is one somebody
    /// waits for. (One written to since starts over anyway.)
    fn make_way(&mut self, v: &mut dyn View, scope: Option<&str>) {
        let Some(st) = &self.stage else { return };
        let need = self.needed(scope);
        let wanted = self.moves.iter().zip(&need).any(|(m, n)| *n && m.first.as_ref() == Some(&st.path));
        if !wanted && !within(&st.path, scope) && self.pick_first(v, scope, &need).is_some() {
            self.unstage(v);
        }
    }
    fn run(&mut self, v: &mut dyn View, port: &mut dyn Port, budget: u32, scope: Option<&str>) -> u32 {
        self.run_sending(v, port, budget, scope, false)
    }
    /// `run`; with `sending`, the first request the port can send without
    /// waiting ends the run, its answer due on a later pass.
    fn run_sending(&mut self, v: &mut dyn View, port: &mut dyn Port, budget: u32, scope: Option<&str>, sending: bool) -> u32 {
        let mut used = 0;
        while self.ready && used < budget && self.flight.is_none() && self.pending(v, scope) {
            if self.stage.is_none() {
                while self.overtake(v) {}
                let Some(next) = self.pick(v, scope) else { break };
                if let Some((r, path, data, then)) = self.start(v, next) {
                    if let Some((f, r)) = self.request(port, sending, r, &path, &data, then, &mut used) {
                        self.land(v, f, r);
                    }
                }
                continue;
            }
            let Some(st) = self.stage.take() else { continue };
            // Written to (or removed) since it was staged: it is queued
            // again, and what was sent of it shows nowhere.
            let Some(data) = v.contents(&st.path).filter(|_| !v.changed().contains(st.path.as_str())) else { continue };
            let end = (st.at + PIECE).min(data.len());
            let last = end == data.len();
            let flags = FORCE | if st.at == 0 { FIRST } else { 0 } | if last { LAST } else { 0 };
            let (r, to, piece) = (self.req(PUT, flags, st.at as u64, st.time).of_mode(v.mode(&st.path)), st.to.clone(), &data[st.at..end]);
            // What the volume holds once this is the last piece: the file as it was sent.
            let keep = (last && data.len() <= KEEP).then(|| data.to_vec());
            if let Some((f, r)) = self.request(port, sending, r, &to, piece, Then::Piece { st, end, last, keep }, &mut used) {
                self.land(v, f, r);
            }
        }
        used
    }
    /// The request `next` begins with, its path, its data (`RENAME`: the new
    /// name) and what to do with its answer. None: nothing to ask, or a file
    /// that is in `stage` now.
    fn start(&mut self, v: &mut dyn View, next: Next) -> Option<(Req, String, Vec<u8>, Then)> {
        let ask = |s: &Self, op, flags, path: &str, then| Some((s.req(op, flags, 0, 0), String::from(path), Vec::new(), then));
        let i = match next {
            Next::Move(i) => i,
            Next::Name(path) => {
                v.set_changed(&path, false);
                if key(&path).is_none() {
                    return None; // never kept: nothing to send, nothing to remove
                }
                if v.is_dir(&path) {
                    makes_folders(v, &path, true);
                    let r = self.req(MKDIR, FORCE, 0, 0).of_mode(v.mode(&path));
                    return Some((r, path.clone(), Vec::new(), Then::Dir(path)));
                }
                let Some(data) = v.contents(&path) else { return ask(self, REMOVE, 0, &path, Then::Gone(path.clone())) };
                if v.stored(&path) == Some(data) || v.away(&path) {
                    if v.touched(&path) {
                        let r = self.req(CHMOD, 0, 0, v.mtime(&path)).of_mode(v.mode(&path));
                        return Some((r, path.clone(), Vec::new(), Then::Attr(path)));
                    }
                    self.forget(&path); // opened for writing, not changed
                } else {
                    self.evict_on_commit.retain(|p| *p != path);
                    makes_folders(v, &path, false);
                    self.stage = Some(Stage { time: v.mtime(&path), to: path.clone(), path, at: 0 });
                }
                return None;
            }
        };
        let m = &mut self.moves[i];
        let then = |m: &Move, step| Then::Moved { from: m.from.clone(), to: m.to.clone(), step };
        if let Some(p) = m.clear.last().cloned() {
            let then = then(m, Step::Clear);
            return ask(self, REMOVE, 0, &p, then);
        }
        let (from, to, go) = (m.from.clone(), m.to.clone(), then(m, Step::Go));
        if to.is_empty() {
            return ask(self, REMOVE, 0, &from, go);
        }
        if !m.there && (m.dir || m.first.is_some()) {
            // Only a folder can be listed.
            let (op, then) = (if m.dir { LIST } else { STAT }, then(m, Step::Look));
            return ask(self, op, 0, &from, then);
        }
        if let Some(now) = m.first.clone() {
            v.set_changed(&now, false);
            match v.contents(&now) {
                Some(data) if v.stored(&now) != Some(data) && !v.away(&now) => {
                    self.evict_on_commit.retain(|p| *p != now);
                    let to = if m.over { to } else { from };
                    makes_folders(v, &to, false);
                    self.stage = Some(Stage { time: v.mtime(&now), to, path: now, at: 0 });
                }
                _ => {
                    m.first = None; // as it was stored
                    if v.touched(&now) {
                        v.set_changed(&now, true); // (but for its mode, which goes after the rename)
                    }
                }
            }
            return None;
        }
        makes_folders(v, &to, false);
        Some((self.req(RENAME, FORCE, 0, 0), from, rel(&to).to_vec(), go))
    }
    /// A request for the changed name `path` was answered `e`. A failure
    /// keeps it queued: nothing of a replacement shows on the volume.
    fn done(&mut self, v: &mut dyn View, path: String, e: Option<i32>) {
        let before = self.bad(&path);
        self.forget(&path);
        let Some(e) = e else { return };
        v.set_changed(&path, true);
        if e == ESTALE {
            return;
        }
        let bad = Bad::new(e, before, size(v, &path));
        if bad.why == Why::Io {
            // The old file, or the new one if only the reply was lost.
            v.set_stored(&path, None);
        }
        self.bad.push((path, bad));
    }

    // ---- what goes next ----

    /// The renames `scope` waits for: those about it, and what comes before them.
    fn needed(&self, scope: Option<&str>) -> Vec<bool> {
        let mut need = alloc::vec![scope.is_none(); self.moves.len()];
        for i in (0..self.moves.len()).rev() {
            let m = &self.moves[i];
            need[i] |= scope.is_some_and(|s| m.touches(s)) || (i + 1..self.moves.len()).any(|k| need[k] && m.meets(&self.moves[k]));
        }
        need
    }
    /// Can `moves[i]` go now?
    fn free(&self, v: &dyn View, i: usize) -> bool {
        let m = &self.moves[i];
        !m.waits(v) && !self.moves[..i].iter().any(|e| e.meets(m))
    }
    /// Can the changed name `p` be written (or, `gone`, removed) now? A file
    /// after what is left of a folder of its name, a folder's removal after
    /// that of what was in it.
    fn ready_for(&self, v: &dyn View, p: &str, gone: bool) -> bool {
        there(v, p) != gone
            && (v.is_dir(p) || left_in(v, p).next().is_none())
            && !self.bad(p).is_some_and(|b| b.waits(size(v, p)))
            && !self.moves.iter().any(|m| m.touches(p))
    }
    /// The next thing to send for `scope`: what is to be written, else a
    /// rename, else what is to go.
    fn pick(&self, v: &dyn View, scope: Option<&str>) -> Option<Next> {
        let need = self.needed(scope);
        if let Some(next) = self.pick_first(v, scope, &need) {
            return Some(next);
        }
        let name = |p: &String| Next::Name(p.clone());
        let goes = |scope: Option<&str>| v.changed().iter().rev().find(|p| within(p, scope) && self.ready_for(v, p, true));
        let i = (0..need.len()).find(|&i| need[i] && self.free(v, i));
        let old = goes(scope);
        if let Some(p) = i.map(|i| &self.moves[i].from).or(old) {
            // Something else its app wrote may be a copy of it: that goes first.
            let copy = |q: &&String| owner_key(rel(q)) == owner_key(rel(p)) && self.ready_for(v, q, false);
            return v.changed().iter().find(copy).map(name).or(i.map(Next::Move)).or(old.map(name));
        }
        // A save in scope found no room: whatever goes may make some.
        let short = |b: &Bad| b.why != Why::Io;
        let mut moves = self.moves.iter().zip(&need).filter_map(|(m, n)| m.bad.filter(|_| *n));
        if self.bad.iter().any(|b| within(&b.0, scope) && short(&b.1)) || moves.any(|b| short(&b)) {
            return goes(None).map(name).or_else(|| (0..need.len()).find(|&i| self.free(v, i)).map(Next::Move));
        }
        None
    }
    /// What `scope` waits for that takes nothing away: a file or a folder to
    /// write (a folder sorts before what is in it), or a rename.
    fn pick_first(&self, v: &dyn View, scope: Option<&str>, need: &[bool]) -> Option<Next> {
        if let Some(p) = v.changed().iter().find(|p| within(p, scope) && self.ready_for(v, p, false)) {
            return Some(Next::Name(p.clone()));
        }
        let plain = |i: &usize| need[*i] && self.moves[*i].clear.is_empty() && !self.moves[*i].to.is_empty();
        (0..need.len()).filter(plain).find(|&i| self.free(v, i)).map(Next::Move)
    }
    fn forget(&mut self, path: &str) {
        // There is at most one (`done` forgets before it adds).
        if let Some(i) = self.bad.iter().position(|b| b.0 == path) {
            self.bad.swap_remove(i);
        }
    }
}

/// Keeps one app's fsync and sync calls from holding the runtime: each app
/// may send `BURST` requests at once and one more every `REFILL_NS` after
/// (2 MiB, then 1 MiB a second). An app that has used more than that is not
/// served (`ready`) until it is back within its allowance; the call that
/// went over is answered late (`charge` says how late).
pub struct Limiter {
    /// Requests used beyond what has come back (the allowance is `BURST`
    /// minus this): zero to start with, so the static takes no image bytes.
    spent: [i32; APPS],
    last: [u64; APPS],
}
const APPS: usize = 16;
pub const BURST: i32 = 256;
pub const REFILL_NS: u64 = 8_000_000;

impl Limiter {
    pub const fn new() -> Self {
        Limiter { spent: [0; APPS], last: [0; APPS] }
    }
    pub fn ready(&mut self, app: usize, now_ns: u64) -> bool {
        let a = app % APPS;
        let add = now_ns.saturating_sub(self.last[a]) / REFILL_NS;
        if add >= self.spent[a] as u64 {
            self.spent[a] = 0;
            self.last[a] = now_ns;
        } else {
            self.spent[a] -= add as i32;
            self.last[a] += add * REFILL_NS;
        }
        self.spent[a] < BURST
    }
    /// Count `used` requests; returns for how long the app is over.
    pub fn charge(&mut self, app: usize, used: u32) -> u64 {
        let a = app % APPS;
        self.spent[a] = self.spent[a].saturating_add(used.min(i32::MAX as u32) as i32).min(BURST + (1 << 20));
        (self.spent[a] - BURST).max(0) as u64 * REFILL_NS
    }
}
