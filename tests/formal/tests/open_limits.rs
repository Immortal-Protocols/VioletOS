//! G3 (limits hold) and G9 (nothing survives an app) of
//! docs/open-runtime-provable.md, over the shipped runtime/open/limits.rs,
//! tmpquota.rs, fs.rs, fileops.rs, vma.rs and signal.rs (named by `#[path]`
//! in tests/formal/src/rules_limits.rs, nothing copied).
//!
//! Three parts:
//! 1. The table: one row for each thing, `take` at every edge, the steps of
//!    ending an app.
//! 2. The /tmp quota: bounded walks over every short sequence of the calls
//!    syscall.rs makes (ask the quota, then change the file), on the real
//!    `Quota` and the real `Fs`, starting close to each limit.
//! 3. What the table does not hold today, each as a test marked KNOWN
//!    FAILURE and `#[should_panic]`.
//!
//! The Kani harnesses for `take`, the table and signal.rs are in
//! rules_limits.rs. The quota is walked here and not in Kani: it is strings
//! and a map of paths.

use std::collections::BTreeMap;
use violetos_formal::rules_limits::fs::Fs;
use violetos_formal::rules_limits::limits::{self, Cap, End, Key, Release, Res, END, TABLE};
use violetos_formal::rules_limits::tmpquota::{Quota, BYTES, EDQUOT, ENTRIES};
use violetos_formal::rules_limits::{end_place, end_walk, place, signal, ALL, ALL_END};
use violetos_formal::vma;

// ---------------------------------------------------------------------
// 1. The table.
// ---------------------------------------------------------------------

/// `ALL` is every `Res` (`place` has no `_` arm, so a new variant does not
/// compile until it is listed), and each has one row, at its own place.
#[test]
fn every_res_has_exactly_one_row() {
    assert_eq!(ALL.len(), TABLE.len());
    for (n, r) in ALL.into_iter().enumerate() {
        assert_eq!(place(r), n, "{r:?}");
        assert_eq!(r as usize, n, "{r:?}");
        assert_eq!(TABLE.iter().filter(|row| row.res == r).count(), 1, "{r:?}");
        assert_eq!(TABLE[n].res, r, "{r:?}");
    }
}

/// `take` against an oracle that adds in 128 bits, for every row and every
/// pair of `held` and `want` from the edges of the row's number and of
/// usize. (Kani proves the same for all values:
/// kani_limits_take_never_grants_past_cap.)
#[test]
fn take_never_grants_past_a_fixed_cap() {
    for r in ALL {
        let row = TABLE[r as usize];
        let mut edges = vec![0usize, 1, 2, usize::MAX / 2, usize::MAX / 2 + 1, usize::MAX - 1, usize::MAX];
        if let Cap::Fixed(n) = row.cap {
            edges.extend([n.saturating_sub(2), n.saturating_sub(1), n, n + 1, n + 2, n / 2, usize::MAX - n, usize::MAX - n + 1]);
        }
        for &held in &edges {
            for &want in &edges {
                let got = limits::take(r, held, want);
                let want_result = match row.cap {
                    Cap::Fixed(n) if held as u128 + want as u128 > n as u128 => Err(row.errno),
                    _ => Ok(()),
                };
                assert_eq!(got, want_result, "{r:?} held {held} want {want}");
            }
        }
    }
}

/// A row that answers an error at its limit has one to answer: a fixed
/// row's errno is negative or 0 (0: the call drops or cuts short, as its
/// row says), never positive.
#[test]
fn a_rows_error_is_an_error_number() {
    for row in TABLE {
        assert!(row.errno <= 0, "{:?}", row.res);
        // A count kept for one call is given back with the call, by one process.
        if row.release == Release::WithCall {
            assert!(row.key == Key::Process, "{:?}", row.res);
        }
    }
}

/// No step is in `END` twice, every step is in it, it is in `End`'s order,
/// and the two macros `reap` is written with walk it.
#[test]
fn end_has_every_step_once() {
    assert_eq!(ALL_END.len(), END.len());
    for (n, e) in ALL_END.into_iter().enumerate() {
        assert_eq!(end_place(e), n, "{e:?}");
        assert_eq!(END.iter().filter(|x| **x == e).count(), 1, "{e:?}");
        assert_eq!(END[n], e);
    }
    let walked = end_walk();
    assert_eq!(walked, END);
    assert!(limits::END_IN_SLOT <= END.len());
}

/// A row that a step of ending the app gives back names a step of `END`.
#[test]
fn a_row_released_by_a_step_names_one_in_end() {
    for row in TABLE {
        if let Release::By(e) = row.release {
            assert_eq!(END.iter().filter(|x| **x == e).count(), 1, "{:?}", row.res);
        }
    }
}

/// How each row is given back, as the table has it today. This is a pin:
/// a row that changes its release must change here, and the two KNOWN
/// FAILURE tests below say what is wrong with this picture.
#[test]
fn how_each_row_is_released_today() {
    let by = |want: fn(Release) -> bool| -> Vec<Res> { ALL.into_iter().filter(|r| want(TABLE[*r as usize].release)).collect() };
    // Held across calls and given back by a step of END.
    assert_eq!(
        by(|x| matches!(x, Release::By(_))),
        [Res::Frames, Res::Thread, Res::Fd, Res::Pipe, Res::PipeBytes, Res::Socket, Res::Name, Res::EpollEntry, Res::TmpBytes, Res::TmpEntries, Res::Endpoint]
    );
    // Part of the App value: no step, the drop gives them back.
    assert_eq!(by(|x| x == Release::WithApp), [Res::Slot, Res::Child, Res::Timer, Res::Pending, Res::Event, Res::Heap]);
    // Not held once the call has answered.
    assert_eq!(by(|x| x == Release::WithCall), [Res::PathBytes, Res::ArgStrings, Res::ArgBytes, Res::PollSet]);
    // Not given back when the app ends.
    assert_eq!(by(|x| x == Release::Never), [Res::DataBytes]);
    // The steps that give a row back.
    let mut steps: Vec<End> = TABLE.iter().filter_map(|row| if let Release::By(e) = row.release { Some(e) } else { None }).collect();
    steps.sort_by_key(|e| *e as u8);
    steps.dedup();
    assert_eq!(steps, [End::AppApi, End::Fds, End::Names, End::Threads, End::Objects, End::Tmp]);
}

/// G9: what an app holds is given back when it ends. The one row that is
/// not is its saved files in /data, which are kept on purpose: they are
/// what the app is for, the Storage service holds and counts them, and
/// removing the app frees them. (Its /tmp was the other, until decision
/// 6a: docs/open-runtime-provable.md.)
#[test]
fn everything_an_app_holds_is_given_back_when_it_ends() {
    let kept: Vec<Res> = ALL.into_iter().filter(|r| TABLE[*r as usize].release == Release::Never).collect();
    assert_eq!(kept, [Res::DataBytes], "not given back when the app ends: {kept:?}");
}

// KNOWN FAILURE: GAP: Heap is Cap::None, so nothing limits the runtime heap an app takes (G3).
#[test]
#[should_panic(expected = "no limit: [Heap]")]
fn every_row_has_a_limit() {
    let open: Vec<Res> = ALL.into_iter().filter(|r| TABLE[*r as usize].cap == Cap::None).collect();
    assert!(open.is_empty(), "no limit: {open:?}");
}

// ---------------------------------------------------------------------
// The shipped sources, read as text, for what only the glue decides.
// ---------------------------------------------------------------------

fn source(name: &str) -> String {
    let path = format!("{}/../../runtime/open/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The text of syscall.rs or sockets.rs from `from` up to `to`.
fn part<'a>(src: &'a str, from: &str, to: &str) -> &'a str {
    let start = src.find(from).unwrap_or_else(|| panic!("no '{from}'"));
    let len = src[start..].find(to).unwrap_or_else(|| panic!("no '{to}' after '{from}'"));
    &src[start..start + len + to.len()]
}

/// `fd_number` on every table of up to 6 numbers and every start near it,
/// against the rule said another way: the lowest free number at or above
/// `from`, the table's end (or `from` past it) when none is free. (Kani
/// proves the same for any start: kani_limits_fd_number_is_lowest_free.)
#[test]
fn fd_number_is_the_lowest_free_number() {
    for len in 0..=6usize {
        for taken in 0..1u32 << len {
            let fds: Vec<Option<()>> = (0..len).map(|k| (taken >> k & 1 == 1).then_some(())).collect();
            for from in 0..=len + 2 {
                let want = (from..len).find(|&k| fds[k].is_none()).unwrap_or(len.max(from));
                assert_eq!(limits::fd_number(&fds, from), Ok(want), "{fds:?} from {from}");
            }
        }
    }
}

/// No call gets a descriptor number at or past FDS: a full table answers
/// EMFILE from every start, a start at or past FDS does on any table, and
/// a table with one free number gives that one and no other.
#[test]
fn fd_number_never_gives_a_number_past_the_limit() {
    let emfile = Err(TABLE[Res::Fd as usize].errno);
    assert_eq!(emfile, Err(-24));
    let mut fds: Vec<Option<()>> = vec![Some(()); limits::FDS];
    for from in 0..limits::FDS + 2 {
        assert_eq!(limits::fd_number(&fds, from), emfile, "from {from}");
    }
    for from in [limits::FDS, limits::FDS + 1, 0x7fff_ffff, usize::MAX - 1, usize::MAX] {
        assert_eq!(limits::fd_number(&[None::<()>; 3], from), emfile, "from {from}");
        assert_eq!(limits::fd_number(&[None::<()>; 0], from), emfile, "from {from}");
    }
    for free in [0, 1, 511, limits::FDS - 2, limits::FDS - 1] {
        fds[free] = None;
        for from in 0..limits::FDS {
            assert_eq!(limits::fd_number(&fds, from), if from <= free { Ok(free) } else { emfile }, "free {free} from {from}");
        }
        fds[free] = Some(());
    }
    // A shorter table grows one at a time up to the limit and no further.
    let mut fds: Vec<Option<()>> = Vec::new();
    while let Ok(n) = limits::fd_number(&fds, 0) {
        assert_eq!(n, fds.len());
        fds.push(Some(()));
    }
    assert_eq!(fds.len(), limits::FDS);
    // A table that is longer than the limit (none can be made) still gives nothing past it.
    let long: Vec<Option<()>> = vec![None; limits::FDS + 4];
    assert_eq!(limits::fd_number(&long, limits::FDS), emfile);
}

/// syscall.rs and sockets.rs do not build here, so this is a scan of their
/// text and not a run: the descriptor table is made longer in two places
/// only. One is `install_ref`, up to the number `fd_number` gave. The other
/// is dup2, up to a target it has compared with the limit. `install`, dup,
/// fcntl F_DUPFD, `add_fd` and recvmsg's SCM_RIGHTS all go to
/// `install_ref`. (mod.rs pushes the three standard descriptors of a new
/// process onto an empty table.)
#[test]
fn the_descriptor_table_grows_only_where_the_limit_is_asked() {
    let syscall = source("syscall.rs");
    let sockets = source("sockets.rs");
    let install_ref = part(&syscall, "    pub(super) fn install_ref(&mut self", "\n    }\n");
    assert!(install_ref.contains("limits::fd_number(&app.fds, from)"), "install_ref does not ask fd_number");
    assert!(install_ref.contains("while app.fds.len() <= pos {"), "install_ref changed: fix this scan");
    assert_eq!(install_ref.matches("app.fds.push(").count(), 1);
    // dup2 and dup3: the target number.
    let dup2 = part(&syscall, "let target = a[1] as usize;", "Done(target as i32)");
    assert!(dup2.contains("if target >= super::limits::FDS {\n                    return Done(EBADF);"), "dup2 does not compare its target");
    assert_eq!(dup2.matches("app.fds.push(").count(), 1);
    // Nowhere else.
    assert_eq!(syscall.matches("app.fds.push(").count(), 2, "syscall.rs makes the descriptor table longer somewhere new");
    assert_eq!(sockets.matches("app.fds.push(").count(), 0, "sockets.rs makes the descriptor table longer");
    // The callers that used to add for themselves.
    assert!(part(&syscall, "    fn install(&mut self", "\n    }\n").contains("self.install_ref(i, Rc::new(RefCell::new(f)), from)"));
    assert!(part(&syscall, "if n == 41 {", "}").contains("return Done(self.install_ref(i, f, 0));"), "dup moved: fix this scan");
    assert!(part(&sockets, "    fn add_fd(&mut self", "\n    }\n").contains("self.install_ref(i, "));
    assert!(sockets.contains("let new_fd = self.install_ref(i, f.clone(), 0);"), "recvmsg moved: fix this scan");
    // F_DUPFD: a lowest number at or past the limit is EINVAL, before anything is added.
    assert!(
        syscall.contains("0 | 1030 if arg as usize >= super::limits::FDS => Done(EINVAL),\n            0 | 1030 => Done(self.install_ref(i, f, arg as usize)),"),
        "fcntl moved: fix this scan"
    );
}

/// An epoll instance holds at most FDS entries: its row says so, and the
/// text of `epoll_ctl` (a scan, not a run) adds an entry only for a number
/// that is an open descriptor, so below FDS by the tests above, and only
/// when the instance has none for that number.
#[test]
fn epoll_interest_is_bounded_by_the_descriptor_limit() {
    let row = TABLE[Res::EpollEntry as usize];
    assert!(row.cap == Cap::Fixed(limits::FDS));
    // No call is refused at it: the descriptor limit refuses first.
    assert_eq!(row.errno, 0);
    let syscall = source("syscall.rs");
    let ctl = part(&syscall, "    fn epoll_ctl(&mut self", "\n    }\n");
    let open = ctl.find("if self.file(i, fd).is_none() {\n            return Done(EBADF);").expect("epoll_ctl no longer refuses a closed descriptor");
    let once = ctl.find("let existing = interest.iter().position(|e| e.0 == fd);").expect("epoll_ctl moved: fix this scan");
    let exists = ctl.find("(1, Some(_)) => Done(EEXIST),").expect("epoll_ctl moved: fix this scan");
    let add = ctl.find("interest.push((fd, mask, data));").expect("epoll_ctl moved: fix this scan");
    assert!(open < once && once < exists && exists < add);
    assert_eq!(ctl.matches("interest.push(").count(), 1);
    // `file` finds a descriptor in the table and nowhere else.
    assert!(syscall.contains("self.apps[i].as_ref()?.fds.get(fd as usize)?.clone()"), "file moved: fix this scan");
}

/// `take` is asked for descriptors: `fd_number` asks it, and the runtime's
/// one place that adds a descriptor asks `fd_number`. (The other rows are
/// still compared where they are taken, by their named constants.)
#[test]
fn take_is_asked_for_descriptors() {
    let limits_rs = source("limits.rs");
    assert!(part(&limits_rs, "pub fn fd_number<T>(", "\n}\n").contains("take(Res::Fd, n, 1)"));
    assert!(source("syscall.rs").contains("super::limits::fd_number("));
}

// ---------------------------------------------------------------------
// signal.rs: PENDING_MAX and TIMERS_MAX.
// ---------------------------------------------------------------------

/// Whatever is queued, in any order tried here, a queue never holds more
/// than PENDING_MAX, and a standard signal is in it at most once. (Kani
/// proves the single step for any queue up to 65 long:
/// kani_limits_pending_queue_never_passes_max.)
#[test]
fn a_pending_queue_stops_at_pending_max() {
    // Every signal number, round and round, far past the limit.
    let mut q = Vec::new();
    let mut state = 1u32;
    for step in 0..20_000u32 {
        state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        let signo = if step % 3 == 0 { step % 70 } else { (state >> 16) % 70 };
        let before = q.len();
        let added = signal::queue(&mut q, signal::Info { signo, ..Default::default() });
        assert_eq!(q.len(), before + added as usize);
        assert!(q.len() <= signal::PENDING_MAX);
        if before == signal::PENDING_MAX {
            assert!(!added);
        }
        for s in 1..32 {
            assert!(q.iter().filter(|p| p.signo == s).count() <= 1);
        }
        if step % 97 == 0 && !q.is_empty() {
            q.remove((state as usize >> 8) % q.len());
        }
    }
    // Real-time signals alone reach the limit exactly.
    let mut q = Vec::new();
    for _ in 0..signal::PENDING_MAX {
        assert!(signal::queue(&mut q, signal::Info { signo: 40, ..Default::default() }));
    }
    assert!(!signal::queue(&mut q, signal::Info { signo: 41, ..Default::default() }));
    assert_eq!(q.len(), signal::PENDING_MAX);
}

/// timer_create takes the id `free_id` gives and answers EAGAIN on None
/// (syscall.rs): started empty, the list reaches TIMERS_MAX ids, all
/// different and below TIMERS_MAX, and then no more, in any order of
/// deleting and making tried here. setitimer's one timer (id ITIMER) is
/// beside those: the list is TIMERS_MAX + 1 long at most.
#[test]
fn free_id_stops_at_timers_max() {
    let mut timers: Vec<signal::Timer> = Vec::new();
    let mut state = 7u32;
    for step in 0..5_000 {
        state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        if step == 100 {
            timers.push(signal::Timer { id: signal::ITIMER, ..Default::default() });
        }
        if (state >> 16) % 4 == 0 && !timers.is_empty() {
            let k = (state as usize >> 8) % timers.len();
            if timers[k].id != signal::ITIMER {
                timers.remove(k);
            }
        } else {
            match signal::free_id(&timers) {
                Some(id) => {
                    assert!((id as usize) < signal::TIMERS_MAX);
                    assert!(timers.iter().all(|t| t.id != id));
                    // The smallest free one.
                    assert!((0..id).all(|lower| timers.iter().any(|t| t.id == lower)));
                    timers.push(signal::Timer { id, ..Default::default() });
                }
                None => assert_eq!(timers.iter().filter(|t| t.id != signal::ITIMER).count(), signal::TIMERS_MAX),
            }
        }
        let posix = timers.iter().filter(|t| t.id != signal::ITIMER).count();
        assert!(posix <= signal::TIMERS_MAX);
        assert!(timers.len() <= signal::TIMERS_MAX + 1);
    }
    let full: Vec<signal::Timer> = (0..signal::TIMERS_MAX as u32).map(|id| signal::Timer { id, ..Default::default() }).collect();
    assert_eq!(signal::free_id(&full), None);
    for gone in 0..signal::TIMERS_MAX {
        let mut one_less = full.clone();
        one_less.remove(gone);
        assert_eq!(signal::free_id(&one_less), Some(gone as u32));
    }
}

// ---------------------------------------------------------------------
// 2. The /tmp quota.
// ---------------------------------------------------------------------

const MIB: usize = 1 << 20;
/// The step vma.rs `resize_file` grows a file past 64 KiB by.
const STEP: usize = 1 << 20;

/// The runtime's file system and its /tmp quota, with the calls of
/// syscall.rs that reach the quota written as syscall.rs has them: ask
/// `Quota::grow`, then change the file by the shipped `Fs` call. `payer`
/// is the rule of tmpquota.rs's first lines, kept apart from the quota's
/// own private list: a path is charged to the app that made it, that grew
/// it last or that moved it into /tmp, and to nobody once it is deleted or
/// moved out of /tmp.
struct World {
    fs: Fs,
    quota: Quota,
    payer: BTreeMap<String, String>,
    /// What the quota was asked and answered, for the checks after each call.
    asked: Option<Asked>,
}

struct Asked {
    owner: String,
    /// Bytes and entries the owner would hold, counted the way tmpquota.rs
    /// says it counts: the buffers of its other files, and this one at the
    /// buffer the call will leave it with (vma.rs `grown`).
    bytes: usize,
    entries: usize,
    granted: bool,
}

impl World {
    fn new() -> World {
        World { fs: Fs::new(&[]), quota: Quota::new(), payer: BTreeMap::new(), asked: None }
    }

    /// Bytes of buffer and entries in /tmp that `owner` pays for.
    fn held(&self, owner: &str) -> (usize, usize) {
        let mut sum = (0, 0);
        for (p, o) in &self.payer {
            if o == owner {
                assert!(p.starts_with("/tmp/") && self.fs.stat(p).is_some(), "{p}");
                sum.0 += self.fs.held(p);
                sum.1 += 1;
            }
        }
        sum
    }

    /// syscall.rs `tmp_grow`, the part that is the quota's.
    fn grow(&mut self, owner: &str, path: &str, end: u64) -> Result<(), i32> {
        if !path.starts_with("/tmp/") {
            return Ok(());
        }
        let len = self.fs.stat(path).map(|s| s.size as usize);
        let exists = len.is_some();
        let held = self.fs.held(path);
        let r = self.quota.grow(&self.fs, owner, path, end);
        // Longer than a file may be, or within what it holds already: the
        // quota is not asked anything new and nobody new pays.
        if end > vma::FILE_MAX || (end as usize <= held && exists) {
            assert_eq!(r, Ok(()));
            self.asked = None;
            return r;
        }
        self.answered(owner, path, vma::grown(len.unwrap_or(0), held, end as usize), r)
    }

    /// The quota answered `r` when `owner` asked for `path` with a buffer
    /// of `bytes`: what it was asked, and who pays if it was granted.
    fn answered(&mut self, owner: &str, path: &str, mut bytes: usize, r: Result<(), i32>) -> Result<(), i32> {
        let mut entries = 1;
        for (p, o) in &self.payer {
            if o == owner && p != path {
                bytes += self.fs.held(p);
                entries += 1;
            }
        }
        self.asked = Some(Asked { owner: owner.into(), bytes, entries, granted: r.is_ok() });
        if r.is_ok() {
            self.payer.insert(path.into(), owner.into());
        } else {
            assert_eq!(r, Err(EDQUOT));
        }
        r
    }

    /// openat with O_CREAT (and O_TRUNC if `truncate`).
    fn open_create(&mut self, owner: &str, path: &str, truncate: bool) -> Result<(), i32> {
        if self.fs.stat(path).is_none() {
            self.grow(owner, path, 0)?;
        }
        if !self.fs.create(path, true, truncate, 0) {
            self.forget_if_gone(path);
            return Err(-2);
        }
        Ok(())
    }

    /// open with O_CREAT, then a write or pwrite of bytes ending at `end`.
    fn write(&mut self, owner: &str, path: &str, end: u64) -> Result<(), i32> {
        self.open_create(owner, path, false)?;
        self.check_asked("the open before a write");
        self.grow(owner, path, end)?;
        let r = self.fs.write_at(path, end - 1, false, &[1], 0).map(|_| ());
        self.forget_if_gone(path);
        r
    }

    /// ftruncate to `len`.
    fn truncate(&mut self, owner: &str, path: &str, len: u64) -> Result<(), i32> {
        self.grow(owner, path, len)?;
        let r = self.fs.resize(path, len, 0);
        self.forget_if_gone(path);
        r
    }

    fn mkdir(&mut self, owner: &str, path: &str) -> Result<(), i32> {
        if self.fs.stat(path).is_some() {
            return Err(-17);
        }
        self.grow(owner, path, 0)?;
        let r = self.fs.mkdir(path);
        self.forget_if_gone(path);
        r
    }

    /// unlink (`dir` false) or rmdir. The quota is not told: it finds out
    /// the next time it counts.
    fn unlink(&mut self, path: &str, dir: bool) -> Result<(), i32> {
        self.fs.unlink(path, dir)?;
        self.payer.remove(path);
        Ok(())
    }

    /// rename, as syscall.rs has it: a file that comes into /tmp from
    /// elsewhere is asked for with its buffer (`moved_in`), then the file
    /// moves, then the quota is told the new name.
    fn rename(&mut self, owner: &str, from: &str, to: &str) -> Result<(), i32> {
        let moved_in = to.starts_with("/tmp/") && !from.starts_with("/tmp/");
        if moved_in {
            if let Some(st) = self.fs.stat(from) {
                let bytes = (st.size as usize).max(self.fs.held(from));
                let r = self.quota.moved_in(&self.fs, owner, from, to, st.size);
                self.answered(owner, to, bytes, r)?;
            }
        }
        let r = self.fs.rename(from, to);
        if r.is_ok() {
            self.quota.renamed(from, to);
            let was = self.payer.remove(from);
            if !moved_in {
                // Within /tmp whoever paid for it still does. Out of /tmp nobody does.
                self.payer.remove(to);
                if let Some(o) = was.filter(|_| to.starts_with("/tmp/")) {
                    self.payer.insert(to.into(), o);
                }
            }
        }
        self.forget_if_gone(to);
        r
    }

    /// A grow that was granted for a file the call then could not make
    /// charges nobody: the quota drops what is not there.
    fn forget_if_gone(&mut self, path: &str) {
        if self.fs.stat(path).is_none() {
            self.payer.remove(path);
        }
    }

    /// The quota grants exactly what is within both limits, counted its
    /// own way. So it keeps the list the rule says, and it neither passes
    /// a limit nor refuses within one.
    fn check_asked(&mut self, what: &str) {
        if let Some(a) = self.asked.take() {
            let within = a.bytes <= BYTES && a.entries <= ENTRIES;
            assert_eq!(a.granted, within, "{what}: {} asked for {} bytes, {} entries", a.owner, a.bytes, a.entries);
        }
    }

    /// What must hold after every call. `slack` is how far past BYTES the
    /// buffers of one app may be (0 is the rule as tmpquota.rs states it).
    fn check(&mut self, owners: &[&str], slack: usize, what: &dyn Fn() -> String) {
        self.check_asked(&what());
        for o in owners {
            let (bytes, entries) = self.held(o);
            assert!(entries <= ENTRIES, "{}: {o} keeps {entries} entries in /tmp", what());
            assert!(bytes <= BYTES + slack, "{}: {o} keeps {bytes} bytes in /tmp, {} past the limit", what(), bytes - BYTES);
        }
    }
}

/// One call an app makes, for the walks.
#[derive(Clone, Copy, Debug)]
enum Op {
    Create(&'static str, &'static str),
    CreateTrunc(&'static str, &'static str),
    Write(&'static str, &'static str, usize),
    Truncate(&'static str, &'static str, usize),
    Mkdir(&'static str, &'static str),
    Unlink(&'static str),
    Rmdir(&'static str),
    Rename(&'static str, &'static str, &'static str),
}

impl Op {
    fn run(self, w: &mut World) {
        // The answer is not looked at: a refused call is one of the cases.
        let _ = match self {
            Op::Create(o, p) => w.open_create(o, p, false),
            Op::CreateTrunc(o, p) => w.open_create(o, p, true),
            Op::Write(o, p, end) => w.write(o, p, end as u64),
            Op::Truncate(o, p, len) => w.truncate(o, p, len as u64),
            Op::Mkdir(o, p) => w.mkdir(o, p),
            Op::Unlink(p) => w.unlink(p, false),
            Op::Rmdir(p) => w.unlink(p, true),
            Op::Rename(o, from, to) => w.rename(o, from, to),
        };
    }
}

/// Every sequence of `ops` up to `depth` long, each from the state `reset`
/// leaves (a walk shares one World: making 16 MiB afresh for every
/// sequence would take minutes). `reset` is itself calls an app can make,
/// so the whole walk is one long real sequence and the check after every
/// call is sound. Returns how many sequences ran.
fn walk(w: &mut World, ops: &[Op], depth: usize, owners: &[&str], slack: usize, reset: &dyn Fn(&mut World)) -> usize {
    let mut ran = 0;
    for len in 1..=depth {
        let mut at = vec![0usize; len];
        'sequences: loop {
            reset(w);
            w.asked = None;
            w.check(owners, slack, &|| String::from("after reset"));
            for k in 0..len {
                ops[at[k]].run(w);
                w.check(owners, slack, &|| format!("{:?}", at[..=k].iter().map(|&i| ops[i]).collect::<Vec<_>>()));
            }
            ran += 1;
            // The next sequence, counting in base ops.len().
            let mut k = len;
            loop {
                if k == 0 {
                    break 'sequences;
                }
                k -= 1;
                at[k] += 1;
                if at[k] < ops.len() {
                    break;
                }
                at[k] = 0;
            }
        }
    }
    ran
}

/// Entries. App "a" starts two below ENTRIES. Every sequence, up to 3
/// calls long, of 21 calls by "a" and by "b" (another app, which may write
/// a file "a" shares): making files and a folder, deleting, renaming
/// within /tmp, into it and out of it, growing the other's file. After
/// every call no app keeps more than ENTRIES entries, and the quota granted
/// exactly what was within the limits.
/// Bound: 3 calls from that start, three file names and one folder.
/// Does not cover: longer sequences, more than two apps.
#[test]
fn tmp_walk_no_app_passes_its_entry_limit() {
    let mut w = World::new();
    for k in 0..ENTRIES - 2 {
        w.open_create("a", &format!("/tmp/f{k}"), false).unwrap();
    }
    assert_eq!(w.held("a"), (0, ENTRIES - 2));
    let ops = [
        Op::Create("a", "/tmp/x"),
        Op::Create("a", "/tmp/y"),
        Op::Create("a", "/tmp/z"),
        Op::Create("b", "/tmp/x"),
        Op::Create("b", "/tmp/y"),
        Op::CreateTrunc("b", "/tmp/z"),
        Op::Mkdir("a", "/tmp/d"),
        Op::Write("a", "/tmp/x", 1),
        Op::Write("b", "/tmp/x", 2),
        Op::Write("a", "/tmp/y", 3),
        Op::Unlink("/tmp/x"),
        Op::Unlink("/tmp/y"),
        Op::Unlink("/tmp/f0"),
        Op::Rmdir("/tmp/d"),
        Op::Rename("a", "/tmp/x", "/tmp/y"),
        Op::Rename("b", "/tmp/y", "/tmp/z"),
        Op::Rename("a", "/tmp/z", "/tmp/f1"),
        // Into /tmp from elsewhere, and out of it.
        Op::Create("a", "/data/m"),
        Op::Rename("a", "/data/m", "/tmp/x"),
        Op::Rename("b", "/data/m", "/tmp/y"),
        Op::Rename("a", "/tmp/f0", "/data/m"),
    ];
    let reset = |w: &mut World| {
        for p in ["/tmp/x", "/tmp/y", "/tmp/z"] {
            let _ = w.unlink(p, false);
        }
        let _ = w.unlink("/tmp/d", true);
        let _ = w.unlink("/data/m", false);
        // f0 and f1 back, and a's again.
        for p in ["/tmp/f0", "/tmp/f1"] {
            let _ = w.unlink(p, false);
            w.open_create("a", p, false).unwrap();
        }
        assert_eq!(w.held("a"), (0, ENTRIES - 2));
        assert_eq!(w.held("b"), (0, 0));
    };
    let ran = walk(&mut w, &ops, 3, &["a", "b"], 0, &reset);
    assert_eq!(ran, 21 + 21 * 21 + 21 * 21 * 21);
    // The limit is reached, not only never passed: two more, then EDQUOT.
    reset(&mut w);
    assert_eq!(w.open_create("a", "/tmp/x", false), Ok(()));
    assert_eq!(w.mkdir("a", "/tmp/d"), Ok(()));
    assert_eq!(w.held("a"), (0, ENTRIES));
    assert_eq!(w.open_create("a", "/tmp/y", false), Err(EDQUOT));
    assert_eq!(w.mkdir("a", "/tmp/e"), Err(EDQUOT));
    // Deleting gives the place back, to the entry.
    assert_eq!(w.unlink("/tmp/d", true), Ok(()));
    assert_eq!(w.open_create("a", "/tmp/y", false), Ok(()));
    assert_eq!(w.open_create("a", "/tmp/z", false), Err(EDQUOT));
    // Another app has its own count.
    assert_eq!(w.open_create("b", "/tmp/z", false), Ok(()));
}

/// What app "a" has left of BYTES at the start of the byte walks: it
/// keeps one file of the largest size (16 MiB) and a second one beside it.
/// Small, so that a walk of thousands of sequences fills little memory.
const ROOM: usize = 256 << 10;

/// The calls of the byte walks.
fn byte_ops() -> Vec<Op> {
    vec![
        // Up to 64 KiB a file's buffer is exactly its length.
        Op::Write("a", "/tmp/x", 65536),
        // One byte more and the buffer is 1 MiB longer (vma.rs resize_file).
        Op::Write("a", "/tmp/x", 65537),
        Op::Write("a", "/tmp/x", ROOM - 65536),
        Op::Write("a", "/tmp/x", ROOM),
        Op::Write("a", "/tmp/x", ROOM + 1),
        Op::Write("a", "/tmp/y", 65536),
        Op::Write("a", "/tmp/y", 65537),
        Op::Write("a", "/tmp/y", ROOM - 65537),
        Op::Write("a", "/tmp/y", ROOM),
        // The other app grows a file "a" made, and makes its own.
        Op::Write("b", "/tmp/x", 65537),
        Op::Write("b", "/tmp/y", ROOM),
        // Cut short (the buffer stays), emptied (it goes), deleted.
        Op::Truncate("a", "/tmp/x", 1),
        Op::Truncate("a", "/tmp/x", 0),
        Op::Truncate("a", "/tmp/y", ROOM),
        Op::CreateTrunc("a", "/tmp/y"),
        Op::Unlink("/tmp/x"),
        Op::Unlink("/tmp/y"),
        Op::Rename("a", "/tmp/x", "/tmp/y"),
        Op::Rename("a", "/tmp/y", "/tmp/x"),
        // A file from elsewhere, whose buffer (1 MiB) is longer than it is,
        // moved into /tmp by either app, and a file moved out.
        Op::Write("a", "/data/m", 65537),
        Op::Rename("a", "/data/m", "/tmp/x"),
        Op::Rename("b", "/data/m", "/tmp/y"),
        Op::Rename("a", "/tmp/y", "/data/m"),
    ]
}

/// Bytes and entries "a" keeps at the start of a byte walk.
const START: (usize, usize) = (BYTES - ROOM, 2);

fn byte_world() -> World {
    let mut w = World::new();
    w.write("a", "/tmp/big", vma::FILE_MAX).unwrap();
    // Written at once, so its buffer is exactly its length.
    w.write("a", "/tmp/big2", (BYTES - vma::FILE_MAX as usize - ROOM) as u64).unwrap();
    assert_eq!(w.held("a"), START);
    w
}

fn byte_reset(w: &mut World) {
    for p in ["/tmp/x", "/tmp/y", "/data/m"] {
        let _ = w.unlink(p, false);
    }
    assert_eq!(w.held("a"), START);
    assert_eq!(w.held("b"), (0, 0));
}

/// Bytes. App "a" starts 256 KiB below BYTES. Every sequence, up to 3
/// calls long, of the 23 calls of `byte_ops`. After every call: the quota
/// granted exactly what was within the limits as it counts (buffers, and
/// the file being grown or moved in at the buffer it will have), and no
/// app's buffers in /tmp are past BYTES by a single byte.
/// Nothing underflows or overflows: this is a debug build, where either
/// panics, and tmpquota.rs keeps no running total to go below zero (it
/// adds the buffers up afresh on each call).
/// Bound: 3 calls from that start, two file names in /tmp and one outside
/// it, sizes at the edges.
/// Does not cover: longer sequences, more than two apps.
#[test]
fn tmp_walk_no_app_passes_its_byte_limit() {
    let mut w = byte_world();
    let ops = byte_ops();
    let ran = walk(&mut w, &ops, 3, &["a", "b"], 0, &byte_reset);
    assert_eq!(ran, 23 + 23 * 23 + 23 * 23 * 23);
    // The limit is reached exactly, and deleting gives the room back.
    // (Files of 64 KiB: a buffer that small is exactly the file's length.)
    byte_reset(&mut w);
    assert_eq!(ROOM, 4 * 65536);
    for q in ["/tmp/q0", "/tmp/q1", "/tmp/q2", "/tmp/q3"] {
        assert_eq!(w.write("a", q, 65536), Ok(()));
    }
    assert_eq!(w.held("a"), (BYTES, 6));
    // (the open is granted, an empty file holds nothing, the byte is not)
    assert_eq!(w.write("a", "/tmp/y", 1), Err(EDQUOT));
    assert_eq!(w.write("a", "/tmp/q0", 65537), Err(EDQUOT));
    assert_eq!(w.unlink("/tmp/q0", false), Ok(()));
    assert_eq!(w.write("a", "/tmp/y", 65536), Ok(()));
    assert_eq!(w.write("a", "/tmp/q0", 1), Err(EDQUOT));
    // Emptying does too. Cutting short does not.
    assert_eq!(w.truncate("a", "/tmp/y", 1), Ok(()));
    assert_eq!(w.write("a", "/tmp/q0", 1), Err(EDQUOT));
    assert_eq!(w.truncate("a", "/tmp/y", 0), Ok(()));
    assert_eq!(w.write("a", "/tmp/q0", 65536), Ok(()));
    assert_eq!(w.held("a"), (BYTES, 7));
    // Another app has its own room.
    assert_eq!(w.write("b", "/tmp/z", vma::FILE_MAX), Ok(()));
    assert_eq!(w.held("b"), (vma::FILE_MAX as usize, 1));
}

/// The step a large file grows by is counted. One byte past 64 KiB makes
/// the buffer 1 MiB longer (vma.rs `resize_file`), so with 256 KiB of room
/// it is refused. (It was granted before, as 65,537 bytes, and the app then
/// held 851,968 bytes past the limit.)
#[test]
fn tmp_a_growth_step_is_counted() {
    let mut w = byte_world();
    assert_eq!(w.held("a").0, 18 * MIB - 256 * 1024);
    // 64 KiB in x: its buffer is 64 KiB.
    assert_eq!(w.write("a", "/tmp/x", 65536), Ok(()));
    assert_eq!(w.fs.held("/tmp/x"), 65536);
    assert_eq!(w.write("a", "/tmp/x", 65537), Err(EDQUOT));
    assert_eq!(w.fs.held("/tmp/x"), 65536);
    assert_eq!(w.held("a"), (18 * MIB - 256 * 1024 + 65536, 3));
    // With room for the step it is granted, and the buffer is what was counted.
    assert_eq!(w.unlink("/tmp/big2", false), Ok(()));
    assert_eq!(w.write("a", "/tmp/x", 65537), Ok(()));
    assert_eq!(w.fs.held("/tmp/x"), 65536 + STEP);
    assert_eq!(w.fs.held("/tmp/x"), vma::grown(65536, 65536, 65537));
    // `grown` is the buffer `resize_file` leaves, at every edge of the step.
    for len in [0usize, 1, 65535, 65536, 65537, STEP, STEP + 1, 3 * STEP] {
        for more in [1usize, 2, 65536, STEP - 1, STEP, STEP + 1, 2 * STEP] {
            let mut file = Vec::new();
            vma::resize_file(&mut file, len as u64, false).unwrap();
            let (held, end) = (file.capacity(), len + more);
            vma::resize_file(&mut file, end as u64, false).unwrap();
            assert_eq!(file.capacity(), vma::grown(len, held, end), "{len} to {end}");
            assert_eq!(file.len(), end);
        }
    }
}

/// A file moved into /tmp from elsewhere is charged to the app that moved
/// it: 16 MiB fits once and is refused the second time. (Before, neither
/// was charged and the app held 32 MiB.)
#[test]
fn tmp_a_file_moved_into_tmp_is_charged() {
    let mut w = World::new();
    for k in 0..2 {
        // /data is not /tmp: the quota is not asked.
        w.open_create("a", "/data/m", false).unwrap();
        w.write("a", "/data/m", vma::FILE_MAX).unwrap();
        let to = format!("/tmp/m{k}");
        assert_eq!(w.rename("a", "/data/m", &to), if k == 0 { Ok(()) } else { Err(EDQUOT) }, "move {k}");
        w.check(&["a"], 0, &|| format!("after moving 16 MiB into /tmp {} times", k + 1));
    }
    assert_eq!(w.held("a"), (vma::FILE_MAX as usize, 1));
    // The refused file is where it was.
    assert!(w.fs.stat("/data/m").is_some() && w.fs.stat("/tmp/m1").is_none());
    // Another app that moves it in pays for it itself.
    assert_eq!(w.rename("b", "/data/m", "/tmp/m1"), Ok(()));
    assert_eq!(w.held("b"), (vma::FILE_MAX as usize, 1));
    w.check(&["a", "b"], 0, &|| String::from("after b moved it in"));
    // What a file holds is its buffer, also when it is longer than the file.
    w.write("a", "/data/n", 65537).unwrap();
    assert_eq!(w.fs.held("/data/n"), STEP);
    assert_eq!(w.rename("a", "/data/n", "/tmp/n"), Ok(()));
    assert_eq!(w.held("a"), (vma::FILE_MAX as usize + STEP, 2));
    assert_eq!(w.write("a", "/tmp/o", STEP as u64 + 1), Err(EDQUOT));
    assert_eq!(w.write("a", "/tmp/o", STEP as u64), Ok(()));
    assert_eq!(w.held("a"), (BYTES, 3));
}

/// The same for entries: the 257th file moved into /tmp is refused.
#[test]
fn tmp_files_moved_into_tmp_are_counted() {
    let mut w = World::new();
    for k in 0..ENTRIES + 1 {
        w.open_create("a", "/data/m", false).unwrap();
        let to = format!("/tmp/m{k}");
        assert_eq!(w.rename("a", "/data/m", &to), if k < ENTRIES { Ok(()) } else { Err(EDQUOT) }, "move {k}");
        w.check(&["a"], 0, &|| format!("after moving {} empty files into /tmp", k + 1));
    }
    assert_eq!(w.held("a"), (0, ENTRIES));
}

/// A file renamed out of /tmp is charged to nobody, where fs.rs keeps
/// /data too (the 32-bit system): the room it had in /tmp is the app's
/// again. (Before, it stayed charged under its new name.)
#[test]
fn tmp_a_file_moved_out_of_tmp_is_charged_to_nobody() {
    let mut w = World::new();
    w.write("a", "/tmp/x", vma::FILE_MAX).unwrap();
    w.write("a", "/tmp/y", 2 * MIB as u64).unwrap();
    assert_eq!(w.held("a"), (BYTES, 2));
    assert_eq!(w.rename("a", "/tmp/x", "/data/x"), Ok(()));
    assert_eq!(w.rename("a", "/tmp/y", "/data/y"), Ok(()));
    assert_eq!(w.held("a"), (0, 0));
    // Nothing of a's is in /tmp, so all of its room is there.
    assert_eq!(w.write("a", "/tmp/z", 1), Ok(()));
    w.check(&["a"], 0, &|| String::from("one byte after moving everything out"));
    assert_eq!(w.write("a", "/tmp/w", vma::FILE_MAX), Ok(()));
    w.check(&["a"], 0, &|| String::from("16 MiB after moving everything out"));
}

/// G9, by the quota and the file layer themselves: when an app's last
/// process ends, `reap`'s step End::Tmp (mod.rs `own_tmp_ends`) deletes
/// the folder that is its /tmp and tells the quota. The app starts again
/// with all of its room, another app's files and charge are as they were,
/// and a reserved dot name the app wrote stays, charged to it.
#[test]
fn tmp_files_and_their_charge_end_with_the_app() {
    let mut w = World::new();
    // (paths.rs `own_tmp`)
    let (a, b) = (String::from("/tmp/.own/a"), String::from("/tmp/.own/b"));
    for dir in ["/tmp/.own", a.as_str(), b.as_str()] {
        let _ = w.fs.mkdir(dir);
    }
    assert!(TABLE[Res::TmpBytes as usize].release == Release::By(End::Tmp));
    assert!(TABLE[Res::TmpEntries as usize].release == Release::By(End::Tmp));
    w.write("a", &format!("{a}/big"), vma::FILE_MAX).unwrap();
    w.write("a", &format!("{a}/big2"), (BYTES - vma::FILE_MAX as usize - ROOM) as u64).unwrap();
    w.write("a", "/tmp/.clip", 100).unwrap();
    w.write("b", &format!("{b}/theirs"), 4096).unwrap();
    let (before_b, _) = w.held("b");
    assert_eq!(w.write("a", &format!("{a}/again"), ROOM as u64 + 1), Err(EDQUOT));
    // The app ends.
    w.fs.remove_tmp_tree(&a);
    w.quota.ended(&w.fs, "a");
    assert!(w.fs.stat(&format!("{a}/big")).is_none() && !w.fs.is_dir(&a));
    assert!(w.fs.stat("/tmp/.clip").is_some() && w.fs.stat(&format!("{b}/theirs")).is_some());
    assert_eq!(w.held("b").0, before_b);
    // It starts again: its folder is made, and it has its room less the reserved name.
    w.fs.mkdir(&a).unwrap();
    assert_eq!(w.write("a", &format!("{a}/again"), vma::FILE_MAX), Ok(()));
}
