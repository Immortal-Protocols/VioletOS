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
    // The rows with no number, so that one given a number is added above.
    let rest: Vec<Res> = ALL.into_iter().filter(|r| !matches!(TABLE[*r as usize].cap, Cap::Fixed(_))).collect();
    assert_eq!(rest, [Res::Slot, Res::Frames, Res::Pipe, Res::Socket, Res::EpollEntry, Res::Endpoint, Res::DataBytes, Res::Heap]);
    // The limits signal.rs keeps are the ones its own deciders use.
    let child = signal::Child { pid: 1, status: None, exit_signal: signal::SIGCHLD };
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
