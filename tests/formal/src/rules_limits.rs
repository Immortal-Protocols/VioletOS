//! What an app can hold and what ending it gives back: G3 (limits hold) and
//! G9 (nothing survives an app) of docs/open-runtime-provable.md.
//!
//! The shipped files are named by `#[path]`, as siblings, because limits.rs
//! says `super::{errno, lifecycle, names, signal, slots, tmpquota}`,
//! signal.rs says `super::vma`, tmpquota.rs says `super::fs` and fs.rs says
//! `super::syscall` for five error numbers. Nothing is copied.
//!
//! The Kani harnesses are at the end of this file. The walk over
//! tmpquota.rs is a plain test (tests/open_limits.rs): it is all strings and
//! a map of paths, which Kani does not finish in minutes.

#[path = "../../../runtime/open/errno.rs"]
pub mod errno;
#[path = "../../../runtime/open/lifecycle.rs"]
pub mod lifecycle;
#[path = "../../../runtime/open/names.rs"]
pub mod names;
#[path = "../../../runtime/open/signal.rs"]
pub mod signal;
#[path = "../../../runtime/open/slots.rs"]
pub mod slots;
#[path = "../../../runtime/open/fs.rs"]
pub mod fs;
/// `impl Fs`: create, write_at and resize, the calls syscall.rs makes after
/// it has asked the /tmp quota.
#[path = "../../../runtime/open/fileops.rs"]
pub mod fileops;
#[path = "../../../runtime/open/tmpquota.rs"]
pub mod tmpquota;
#[path = "../../../runtime/open/limits.rs"]
pub mod limits;

/// The one copy of vma.rs this crate has (lib.rs).
pub use crate::vma;

/// fs.rs takes its error numbers from `super::syscall`. In the runtime
/// syscall.rs has them from errno.rs, and so does this.
pub mod syscall {
    pub use super::errno::*;
}

use limits::{End, Res};

/// Every `Res`, in the order it is declared. `place` below does not compile
/// when a variant is added and not listed here.
pub const ALL: [Res; 22] = [
    Res::Slot,
    Res::Frames,
    Res::Thread,
    Res::Fd,
    Res::Pipe,
    Res::PipeBytes,
    Res::Socket,
    Res::Name,
    Res::Child,
    Res::Timer,
    Res::Pending,
    Res::Event,
    Res::PathBytes,
    Res::ArgStrings,
    Res::ArgBytes,
    Res::PollSet,
    Res::EpollEntry,
    Res::TmpBytes,
    Res::TmpEntries,
    Res::Endpoint,
    Res::DataBytes,
    Res::Heap,
];

/// Where `r` is in `ALL`. The match has no `_` arm on purpose.
pub const fn place(r: Res) -> usize {
    match r {
        Res::Slot => 0,
        Res::Frames => 1,
        Res::Thread => 2,
        Res::Fd => 3,
        Res::Pipe => 4,
        Res::PipeBytes => 5,
        Res::Socket => 6,
        Res::Name => 7,
        Res::Child => 8,
        Res::Timer => 9,
        Res::Pending => 10,
        Res::Event => 11,
        Res::PathBytes => 12,
        Res::ArgStrings => 13,
        Res::ArgBytes => 14,
        Res::PollSet => 15,
        Res::EpollEntry => 16,
        Res::TmpBytes => 17,
        Res::TmpEntries => 18,
        Res::Endpoint => 19,
        Res::DataBytes => 20,
        Res::Heap => 21,
    }
}

/// Every `End`, likewise.
pub const ALL_END: [End; 16] = [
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

pub const fn end_place(e: End) -> usize {
    match e {
        End::SharedFiles => 0,
        End::Gpu => 1,
        End::AppApi => 2,
        End::Waits => 3,
        End::Parent => 4,
        End::Fds => 5,
        End::Vpn => 6,
        End::Mic => 7,
        End::WakeLock => 8,
        End::ScreenShare => 9,
        End::Snapshot => 10,
        End::Names => 11,
        End::Threads => 12,
        End::Objects => 13,
        End::Surface => 14,
        End::Tmp => 15,
    }
}

/// The walk `reap` makes (mod.rs), by the two macros of limits.rs. They are
/// `pub(crate)`, so a test outside this crate reaches them through here.
pub fn end_walk() -> alloc::vec::Vec<End> {
    let mut walked = alloc::vec::Vec::new();
    limits::end_in_slot!(|e| walked.push(e));
    limits::end_taken!(|e| walked.push(e));
    walked
}

#[cfg(kani)]
mod proofs {
    use super::limits::{self, Cap, Release, END, TABLE};
    use super::{signal, ALL, ALL_END};
    use alloc::vec::Vec;

    /// Any one `Res`.
    fn any_res() -> limits::Res {
        let i: usize = kani::any();
        kani::assume(i < ALL.len());
        ALL[i]
    }

    // Bound: none. Every row, every `held` and every `want` of a full
    // usize. Covers: `take` answers Ok exactly when held + want (added
    // without wrapping, in 128 bits) is within a fixed row's number, and
    // the row's own error otherwise. Does not cover: whether the runtime
    // asks `take`. It does for descriptors, through `fd_number` below; the
    // other rows are compared where they are taken (tests/open_limits.rs).
    #[kani::proof]
    fn kani_limits_take_never_grants_past_cap() {
        let res = any_res();
        let held: usize = kani::any();
        let want: usize = kani::any();
        let row = TABLE[res as usize];
        let sum = held as u128 + want as u128;
        match (row.cap, limits::take(res, held, want)) {
            (Cap::Fixed(n), Ok(())) => assert!(sum <= n as u128),
            (Cap::Fixed(n), Err(e)) => {
                assert!(sum > n as u128);
                assert!(e == row.errno);
            }
            // A row without a number never refuses.
            (Cap::None | Cap::Rule, r) => assert!(r.is_ok()),
        }
    }

    // Bound: a table of 4 numbers, each taken or free, and any start of a
    // full usize. Covers: the number `fd_number` gives is below FDS, at or
    // above the start, free or past the table's end, with every number
    // between the start and it taken; and it refuses, with the Fd row's
    // error, only a start at or past FDS. Does not cover a table near FDS
    // long: the plain test `fd_number_never_gives_a_number_past_the_limit`
    // (tests/open_limits.rs) walks a full one. Nor that the runtime asks
    // it: syscall.rs does not build here, and a scan of its text stands in.
    #[kani::proof]
    #[kani::unwind(6)]
    fn kani_limits_fd_number_is_lowest_free() {
        let taken: [bool; 4] = kani::any();
        let fds = [taken[0].then_some(()), taken[1].then_some(()), taken[2].then_some(()), taken[3].then_some(())];
        let from: usize = kani::any();
        match limits::fd_number(&fds, from) {
            Ok(n) => {
                assert!(n < limits::FDS);
                assert!(n >= from);
                assert!(n >= fds.len() || !taken[n]);
                // Past the table's end only when the start is, and then it is the start.
                assert!(n <= fds.len() || n == from);
                let k: usize = kani::any();
                if k >= from && k < n {
                    assert!(k < fds.len() && taken[k]);
                }
            }
            Err(e) => {
                assert!(e == TABLE[limits::Res::Fd as usize].errno);
                assert!(from >= limits::FDS);
            }
        }
    }

    // Bound: none (22 rows, the loop is unwound in full). Covers: each
    // `Res` has exactly one row and it is at the place `take` indexes.
    #[kani::proof]
    #[kani::unwind(24)]
    fn kani_limits_table_one_row_per_res() {
        let res = any_res();
        assert!(TABLE[res as usize].res == res);
        assert!(super::place(res) == res as usize);
        let mut rows = 0;
        let mut k = 0;
        while k < TABLE.len() {
            if TABLE[k].res == res {
                rows += 1;
            }
            k += 1;
        }
        assert!(rows == 1);
    }

    // Bound: none (16 steps, any two places). Covers: no step is in `END`
    // twice, every step there is, is in it, and a row released by a step
    // names one that is in it.
    #[kani::proof]
    #[kani::unwind(18)]
    fn kani_limits_end_has_no_duplicate_step() {
        let i: usize = kani::any();
        let j: usize = kani::any();
        kani::assume(i < END.len() && j < END.len());
        if i != j {
            assert!(END[i] != END[j]);
        }
        // `End` has 16 variants (end_place has no `_` arm) and END has 16
        // different ones, so each is there. Said outright too:
        assert!(END[super::end_place(ALL_END[i])] == ALL_END[i]);
        let res = any_res();
        if let Release::By(e) = TABLE[res as usize].release {
            let mut found = 0;
            let mut k = 0;
            while k < END.len() {
                if END[k] == e {
                    found += 1;
                }
                k += 1;
            }
            assert!(found == 1);
        }
    }

    // Bound: none, and nothing is symbolic: the two macros `reap` is
    // written with are run. Covers: they call the steps of `END`, each
    // once, in END's order, the first END_IN_SLOT by the first macro.
    #[kani::proof]
    #[kani::unwind(18)]
    fn kani_limits_end_walk_is_end() {
        let mut walked = [None; 16];
        let mut n = 0;
        limits::end_in_slot!(|e| {
            walked[n] = Some(e);
            n += 1;
        });
        assert!(n == limits::END_IN_SLOT);
        limits::end_taken!(|e| {
            walked[n] = Some(e);
            n += 1;
        });
        assert!(n == END.len());
        let k: usize = kani::any();
        kani::assume(k < END.len());
        assert!(walked[k] == Some(END[k]));
    }

    // Bound: a queue of exactly 0, PENDING_MAX - 1, PENDING_MAX and
    // PENDING_MAX + 1 signals (65, one more than the code can make), each
    // with any signal number; the other fields of `Info` are zero, since
    // `queue` does not read them. Covers: `queue` adds one or nothing, adds
    // nothing to a full queue, and so never makes a queue longer than
    // PENDING_MAX from one within it. Lengths in between are not covered
    // here: with the length symbolic the solver passed 4 GiB.
    fn pending_at(n: usize) {
        let mut q: Vec<signal::Info> = Vec::with_capacity(signal::PENDING_MAX + 2);
        let mut k = 0;
        while k < n {
            q.push(signal::Info { signo: kani::any(), ..Default::default() });
            k += 1;
        }
        let info = signal::Info { signo: kani::any(), ..Default::default() };
        let added = signal::queue(&mut q, info);
        if added {
            assert!(n < signal::PENDING_MAX);
            assert!(q.len() == n + 1);
            assert!(q[n].signo == info.signo);
        } else {
            assert!(q.len() == n);
        }
        if n <= signal::PENDING_MAX {
            assert!(q.len() <= signal::PENDING_MAX);
        }
    }
    #[kani::proof]
    #[kani::unwind(67)]
    fn kani_limits_pending_queue_never_passes_max() {
        pending_at(0);
        pending_at(signal::PENDING_MAX - 1);
        pending_at(signal::PENDING_MAX);
        pending_at(signal::PENDING_MAX + 1);
    }

    // Bound: 3 timers with any ids (ITIMER's among them; ids may repeat,
    // which is a list of fewer). Covers: the id `free_id` gives is below
    // TIMERS_MAX, no timer has it, and it gives one whenever fewer than
    // TIMERS_MAX ids are taken, as here. Does not cover a longer or a
    // full list: the plain test `free_id_stops_at_timers_max`
    // (tests/open_limits.rs) does.
    #[kani::proof]
    #[kani::unwind(34)]
    fn kani_limits_timer_free_id_is_free_and_in_range() {
        let ids: [u32; 3] = kani::any();
        let timers = [
            signal::Timer { id: ids[0], ..Default::default() },
            signal::Timer { id: ids[1], ..Default::default() },
            signal::Timer { id: ids[2], ..Default::default() },
        ];
        match signal::free_id(&timers) {
            Some(id) => {
                assert!((id as usize) < signal::TIMERS_MAX);
                assert!(id != ids[0] && id != ids[1] && id != ids[2]);
                // The smallest free one: with 3 taken it is 3 at most.
                assert!(id <= 3);
            }
            None => assert!(false, "three timers cannot hold 32 ids"),
        }
    }
}
