//! What an app can hold (runtime/open/limits.rs): the table against the
//! constants of the files that enforce each limit, `take` at each limit,
//! and the order of ending an app.
use crate::open::limits::{self, Cap, End, Release, Res, END, TABLE};
use crate::open::{lifecycle, names, signal, tmpquota};

const ALL: [Res; 22] = [
    Res::Slot, Res::Frames, Res::Thread, Res::Fd, Res::Pipe, Res::PipeBytes, Res::Socket, Res::Name,
    Res::Child, Res::Timer, Res::Pending, Res::Event, Res::PathBytes, Res::ArgStrings, Res::ArgBytes,
    Res::PollSet, Res::EpollEntry, Res::TmpBytes, Res::TmpEntries, Res::Endpoint, Res::DataBytes, Res::Heap,
];

#[test]
fn each_row_is_at_its_own_place() {
    for (n, r) in ALL.into_iter().enumerate() {
        assert_eq!(r as usize, n);
        assert_eq!(TABLE[n].res, r);
    }
}

/// A fixed limit is the number the file that enforces it compares with.
#[test]
fn a_fixed_row_is_its_owners_constant() {
    let fixed = |r: Res| match TABLE[r as usize].cap {
        Cap::Fixed(n) => n,
        other => panic!("{r:?}: {other:?}"),
    };
    assert_eq!(fixed(Res::Thread), limits::THREADS);
    assert_eq!(fixed(Res::Fd), limits::FDS);
    assert_eq!(fixed(Res::PipeBytes), lifecycle::APP_PIPE_HARD);
    assert_eq!(fixed(Res::Name), names::PER_OWNER);
    assert_eq!(fixed(Res::Child), signal::MAX_CHILDREN);
    assert_eq!(fixed(Res::Timer), signal::TIMERS_MAX);
    assert_eq!(fixed(Res::Pending), signal::PENDING_MAX);
    assert_eq!(fixed(Res::Event), limits::EVENTS);
    assert_eq!(fixed(Res::PathBytes), limits::PATH_BYTES);
    assert_eq!(fixed(Res::ArgStrings), signal::ARG_STRINGS);
    assert_eq!(fixed(Res::ArgBytes), signal::ARG_BYTES);
    assert_eq!(fixed(Res::PollSet), limits::POLL_SET);
    assert_eq!(fixed(Res::TmpBytes), tmpquota::BYTES);
    assert_eq!(fixed(Res::TmpEntries), tmpquota::ENTRIES);
    // One entry for each descriptor number, so the descriptor limit.
    assert_eq!(fixed(Res::EpollEntry), limits::FDS);
    // The rows with no number, so that one given a number is added above.
    let rest: Vec<Res> = ALL.into_iter().filter(|r| !matches!(TABLE[*r as usize].cap, Cap::Fixed(_))).collect();
    assert_eq!(rest, [Res::Slot, Res::Frames, Res::Pipe, Res::Socket, Res::Endpoint, Res::DataBytes, Res::Heap]);
    // The limits signal.rs keeps are the ones its own deciders use.
    let child = signal::Child { pid: 1, status: None, exit_signal: signal::SIGCHLD, other: false };
    assert!(signal::room_for_child(&vec![child; signal::MAX_CHILDREN - 1]));
    assert!(!signal::room_for_child(&vec![child; signal::MAX_CHILDREN]));
    let timers: Vec<signal::Timer> = (0..signal::TIMERS_MAX as u32).map(|id| signal::Timer { id, ..Default::default() }).collect();
    assert_eq!(signal::free_id(&timers[..signal::TIMERS_MAX - 1]), Some(signal::TIMERS_MAX as u32 - 1));
    assert_eq!(signal::free_id(&timers), None);
    let mut q = Vec::new();
    for _ in 0..signal::PENDING_MAX {
        assert!(signal::queue(&mut q, signal::Info { signo: 40, ..Default::default() }));
    }
    assert!(!signal::queue(&mut q, signal::Info { signo: 40, ..Default::default() }));
}

/// `take` refuses the first one past a fixed limit, with the row's error,
/// and never a row without one.
#[test]
fn take_stops_at_a_fixed_limit() {
    for r in ALL {
        let row = TABLE[r as usize];
        match row.cap {
            Cap::Fixed(n) => {
                assert_eq!(limits::take(r, n - 1, 1), Ok(()), "{r:?}");
                assert_eq!(limits::take(r, n, 0), Ok(()), "{r:?}");
                assert_eq!(limits::take(r, n, 1), Err(row.errno), "{r:?}");
                assert_eq!(limits::take(r, n + 1, 0), Err(row.errno), "{r:?}");
                assert_eq!(limits::take(r, usize::MAX, usize::MAX), Err(row.errno), "{r:?}");
            }
            Cap::None | Cap::Rule => assert_eq!(limits::take(r, usize::MAX, usize::MAX), Ok(()), "{r:?}"),
        }
    }
}

/// Every step is in `END` once, a row released by a step names one of
/// them, and the walk written out for `reap` is `END` in order.
#[test]
fn ending_an_app_is_one_list() {
    for (n, e) in END.into_iter().enumerate() {
        assert_eq!(END.iter().filter(|x| **x == e).count(), 1, "{e:?}");
        assert_eq!(e as usize, n);
        assert_eq!(END.iter().position(|x| *x == e), Some(n));
    }
    for row in TABLE {
        if let Release::By(e) = row.release {
            assert_eq!(END.iter().filter(|x| **x == e).count(), 1, "{:?}", row.res);
        }
    }
    let mut walked: Vec<End> = Vec::new();
    limits::end_in_slot!(|e| walked.push(e));
    assert_eq!(walked.len(), limits::END_IN_SLOT);
    limits::end_taken!(|e| walked.push(e));
    assert_eq!(walked, END);
    // What the order rests on (mod.rs `reap`).
    let at = |e: End| END.iter().position(|x| *x == e).unwrap();
    assert!(at(End::SharedFiles) < limits::END_IN_SLOT && at(End::Gpu) < limits::END_IN_SLOT);
    assert!(at(End::Parent) < at(End::Fds) && at(End::Fds) < at(End::Mic));
    assert!(at(End::Threads) < at(End::Objects));
}

/// `fd_number` is where every new descriptor goes: the lowest free number
/// at or above the one asked for, and none at or past the limit.
#[test]
fn a_new_descriptor_takes_the_lowest_free_number_below_the_limit() {
    const EMFILE: i32 = -24;
    let mut fds: Vec<Option<u8>> = vec![Some(0); 3];
    assert_eq!(limits::fd_number(&fds, 0), Ok(3));
    fds[1] = None;
    assert_eq!(limits::fd_number(&fds, 0), Ok(1));
    assert_eq!(limits::fd_number(&fds, 1), Ok(1));
    assert_eq!(limits::fd_number(&fds, 2), Ok(3));
    // Past the table's end: that number, and the caller makes the table longer.
    assert_eq!(limits::fd_number(&fds, 10), Ok(10));
    assert_eq!(limits::fd_number(&fds, limits::FDS - 1), Ok(limits::FDS - 1));
    // No number at or past the limit, whatever is asked.
    for from in [limits::FDS, limits::FDS + 1, 0x7fff_ffff, usize::MAX] {
        assert_eq!(limits::fd_number(&fds, from), Err(EMFILE), "{from}");
    }
    // A full table: EMFILE from every start, and the freed number again.
    let mut full: Vec<Option<u8>> = vec![Some(0); limits::FDS];
    for from in [0, 1, limits::FDS - 1] {
        assert_eq!(limits::fd_number(&full, from), Err(EMFILE));
    }
    full[700] = None;
    assert_eq!(limits::fd_number(&full, 0), Ok(700));
    assert_eq!(limits::fd_number(&full, 700), Ok(700));
    assert_eq!(limits::fd_number(&full, 701), Err(EMFILE));
    // A table that is too long already (it cannot be made) gives nothing past the limit.
    let long: Vec<Option<u8>> = vec![None; limits::FDS + 8];
    assert_eq!(limits::fd_number(&long, limits::FDS), Err(EMFILE));
    assert_eq!(limits::fd_number(&long, limits::FDS - 1), Ok(limits::FDS - 1));
}

/// An app's calls that add a descriptor stop at the limit: open, dup and
/// fcntl F_DUPFD, which cannot make the table longer than the limit either.
#[test]
fn an_app_opens_dups_and_fcntls_up_to_the_descriptor_limit() {
    use crate::world::*;
    const EMFILE: i32 = -24;
    const F_DUPFD: u32 = 0;
    const F_DUPFD_CLOEXEC: u32 = 1030;
    let mut w = World::boot(Image::new().app("notes", ""));
    let notes = w.open_app("notes");
    let mut p = w.app(notes);
    let first = p.open("/tmp/one", O_RDWR | O_CREAT).unwrap();
    let dup = |p: &mut AppHandle<'_>, fd: i32| p.syscall(41, [fd as u32, 0, 0, 0, 0, 0]);
    let fcntl = |p: &mut AppHandle<'_>, fd: i32, cmd: u32, arg: u32| p.syscall(55, [fd as u32, cmd, arg, 0, 0, 0]);
    // A lowest number no descriptor can have: EINVAL, as on Linux, and the table is not padded.
    let before = w.rt.apps[notes].as_ref().unwrap().fds.len();
    let mut p = w.app(notes);
    for cmd in [F_DUPFD, F_DUPFD_CLOEXEC] {
        for from in [limits::FDS as u32, limits::FDS as u32 + 1, 0x7fff_ffff, u32::MAX] {
            assert_eq!(fcntl(&mut p, first, cmd, from), EINVAL, "{cmd} {from}");
        }
    }
    assert_eq!(w.rt.apps[notes].as_ref().unwrap().fds.len(), before);
    // The highest number there is, then every one below it.
    let mut p = w.app(notes);
    assert_eq!(fcntl(&mut p, first, F_DUPFD, limits::FDS as u32 - 1), limits::FDS as i32 - 1);
    assert_eq!(fcntl(&mut p, first, F_DUPFD, limits::FDS as u32 - 1), EMFILE);
    let mut last = first;
    while last < limits::FDS as i32 - 2 {
        let fd = dup(&mut p, first);
        assert_eq!(fd, last + 1);
        last = fd;
    }
    // Full: each way to one more answers EMFILE.
    assert_eq!(dup(&mut p, first), EMFILE);
    assert_eq!(fcntl(&mut p, first, F_DUPFD, 0), EMFILE);
    assert_eq!(fcntl(&mut p, first, F_DUPFD_CLOEXEC, 5), EMFILE);
    assert_eq!(p.open("/tmp/one", O_RDWR), Err(EMFILE));
    assert_eq!(w.rt.apps[notes].as_ref().unwrap().fds.len(), limits::FDS);
    // A closed number is the next one given.
    let mut p = w.app(notes);
    assert_eq!(p.close(500), Ok(0));
    assert_eq!(fcntl(&mut p, first, F_DUPFD, 501), EMFILE);
    assert_eq!(dup(&mut p, first), 500);
    assert_eq!(dup(&mut p, first), EMFILE);
}
