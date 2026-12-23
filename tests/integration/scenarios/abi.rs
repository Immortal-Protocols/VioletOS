//! The Linux ABI rules that join signal.rs, elf.rs, procmgr.rs and the
//! policy: what targets/qemu/test_abi.py's cfault, part of csig, cproc and
//! charden checked. Register state on delivery, the signal frame on a real
//! stack, VFP and Thumb state, SA_RESTART, timers firing, fork and execve
//! need the real kernel: targets/qemu/test_system.py still runs the C, Rust
//! and Go programs for those.
use crate::open::front::Touched;
use crate::open::fs;
use crate::open::lifecycle::State;
use crate::open::signal::{self, SEGV_ACCERR, SEGV_MAPERR, SIGCONT, SIGKILL, SIGSEGV, SIGSTOP};
use crate::open::vma::Access::{Read, Write};
use crate::world::*;

const CODE: u32 = 0x20d90;
const HANDLER: u32 = 0x21000;
const SIGTSTP: u32 = 20;

fn phone() -> (World, usize) {
    let mut w = World::boot(Image::new().app("csig", "").app("cproc", ""));
    let i = w.open_app("csig");
    (w, i)
}

#[test]
fn a_fault_with_no_handler_ends_the_program_with_status_139() {
    // cfault
    let (mut w, i) = phone();
    assert_eq!(w.app(i).touch(0x1000, Read), Touched::Ended(139));
    assert_eq!(w.logged("csig (pid 101) exited with status 139"), 1);
    assert!(w.running(w.rt.home.unwrap()));
}

#[test]
fn sigsegv_reaches_a_handler_with_maperr_or_accerr() {
    // csig: SIGSEGV caught for unmapped and for read-only memory.
    let (mut w, i) = phone();
    let mut p = w.app(i);
    assert_eq!(p.sigaction(SIGSEGV, HANDLER, 0), Ok(0));
    assert_eq!(p.touch(0x1000, Read), Touched::Signal(SIGSEGV, SEGV_MAPERR));
    assert_eq!(p.touch(CODE, Write), Touched::Signal(SIGSEGV, SEGV_ACCERR));
    assert_eq!(p.delivered(), [(SIGSEGV, HANDLER), (SIGSEGV, HANDLER)]);
    assert!(w.running(i));
    assert_eq!(w.logged("bad memory access"), 0);
}

#[test]
fn a_fault_whose_signal_the_thread_blocks_ends_the_app_despite_a_handler() {
    // syscall.rs fault_signal: a blocked SIGSEGV is not delivered; the app ends.
    let (mut w, i) = phone();
    assert_eq!(w.app(i).sigaction(SIGSEGV, HANDLER, 0), Ok(0));
    w.rt.apps[i].as_mut().unwrap().thread.blocked |= signal::bit(SIGSEGV);
    assert_eq!(w.app(i).touch(0x1000, Read), Touched::Ended(139));
    assert!(!w.running(i));
}

#[test]
fn a_handler_that_never_fixes_the_fault_is_stopped() {
    // signal.rs FAULT_LIMIT: faults delivered with no system call between.
    let (mut w, i) = phone();
    assert_eq!(w.app(i).sigaction(SIGSEGV, HANDLER, 0), Ok(0));
    for _ in 0..signal::FAULT_LIMIT {
        assert_eq!(w.app(i).touch(0x1000, Read), Touched::Signal(SIGSEGV, SEGV_MAPERR));
    }
    assert_eq!(w.app(i).touch(0x1000, Read), Touched::Ended(139));
    // A program that makes calls between faults (a garbage collector's
    // write barrier, Go's nil checks) is never stopped for it.
    let j = w.open_app("csig");
    assert_eq!(w.app(j).sigaction(SIGSEGV, HANDLER, 0), Ok(0));
    for _ in 0..3 * signal::FAULT_LIMIT {
        assert_eq!(w.app(j).touch(0x1000, Read), Touched::Signal(SIGSEGV, SEGV_MAPERR));
        w.app(j).syscall(20, [0; 6]);
    }
    assert!(w.running(j));
}

#[test]
fn sigkill_and_sigstop_cannot_be_caught() {
    let (mut w, i) = phone();
    assert_eq!(w.app(i).sigaction(SIGKILL, HANDLER, 0), Err(EINVAL));
    assert_eq!(w.app(i).sigaction(SIGSTOP, HANDLER, 0), Err(EINVAL));
    assert_eq!(w.app(i).sigaction(65, HANDLER, 0), Err(EINVAL));
    assert_eq!(w.app(i).sigaction(15, HANDLER, 0), Ok(0));
}

#[test]
fn renameat2_replaces_nothing_when_told_so() {
    let (mut w, i) = phone();
    let mut p = w.app(i);
    let at = i64::from(AT_FDCWD) as u64;
    let mut rename = |from: &str, to: &str, flags: u64| {
        assert_eq!((p.write_file("/data/csig.a", b"A"), p.write_file("/data/csig.b", b"B")), (Ok(()), Ok(())));
        let (f, t) = (p.string(0, from), p.string(0x800, to));
        let r = p.syscall64(276, [at, u64::from(f), at, u64::from(t), flags, 0]);
        let kept = [p.read_file("/data/csig.a"), p.read_file("/data/csig.b")].map(|r| r.unwrap_or_default());
        let _ = p.unlink("/data/csig.c");
        (r as i32, kept)
    };
    let both = [b"A".to_vec(), b"B".to_vec()];
    // RENAME_NOREPLACE: a taken name stays, a free one is given.
    assert_eq!(rename("/data/csig.a", "/data/csig.b", 1), (crate::open::syscall::EEXIST, both.clone()));
    assert_eq!(rename("/data/csig.none", "/data/csig.b", 1), (ENOENT, both.clone()));
    assert_eq!(rename("/data/csig.a", "/data/csig.c", 1), (0, [vec![], b"B".to_vec()]));
    // RENAME_EXCHANGE and the rest: not known, and nothing is lost.
    for flags in [2, 3, 4, 1 << 31] {
        assert_eq!(rename("/data/csig.a", "/data/csig.b", flags), (EINVAL, both.clone()), "{flags}");
    }
    assert_eq!(rename("/data/csig.a", "/data/csig.b", 0), (0, [vec![], b"A".to_vec()]));
}

#[test]
fn an_empty_path_names_nothing() {
    // `rm -r ""` of a static program removed the folder it stood in: it looks
    // at "", lists it and removes it with unlinkat, whatever the call's number.
    let (mut w, i) = phone();
    let mut p = w.app(i);
    assert_eq!((p.mkdir("/data/csig"), p.mkdir("/data/csig/in")), (Ok(0), Ok(0)));
    assert_eq!((p.write_file("/data/csig/in/x", b"x"), p.mkdir("/data/csig/in/empty")), (Ok(()), Ok(0)));
    for folder in ["/data/csig/in", "/data/csig/in/empty"] {
        let (cd, name, none) = (p.string(0, folder), p.string(0x400, "new"), p.string(0x800, ""));
        assert_eq!(p.syscall(12, [cd, 0, 0, 0, 0, 0]), 0);
        let fd = p.open(".", O_RDONLY).unwrap() as u32;
        // AArch32: stat64, lstat64, access, open, creat's flags, chdir, mkdir, unlink, rmdir, rename, truncate, truncate64.
        for (n, args) in [
            (195, [none, 0, 0, 0]), (196, [none, 0, 0, 0]), (33, [none, 0, 0, 0]), (5, [none, O_RDONLY, 0, 0]),
            (5, [none, O_WRONLY | O_CREAT | O_TRUNC, 0o644, 0]), (12, [none, 0, 0, 0]), (39, [none, 0o755, 0, 0]),
            (10, [none, 0, 0, 0]), (40, [none, 0, 0, 0]), (38, [none, name, 0, 0]), (38, [cd, none, 0, 0]),
            (92, [none, 0, 0, 0]), (193, [none, 0, 0, 0]),
        ] {
            assert_eq!(p.syscall(n, [args[0], args[1], args[2], args[3], 0, 0]), ENOENT, "{n}");
        }
        // The *at calls by both numbers (openat, mkdirat, unlinkat, fstatat64, faccessat, renameat2), from the
        // working directory, an open one and a descriptor nobody has: Linux looks at the path first.
        for dir in [AT_FDCWD as u32, fd, 999] {
            let (d, e, new) = (dir as i32 as i64 as u64, u64::from(none), u64::from(name));
            for (n32, n64, args) in [
                (322, 56, [d, e, u64::from(O_RDONLY), 0, 0]), (323, 34, [d, e, 0o755, 0, 0]), (328, 35, [d, e, 0, 0, 0]),
                (328, 35, [d, e, 0x200, 0, 0]), (327, 0, [d, e, 0, 0, 0]), (334, 48, [d, e, 0, 0, 0]),
                (382, 276, [d, e, d, new, 0]), (382, 276, [AT_FDCWD as i64 as u64, u64::from(cd), d, e, 0]),
            ] {
                assert_eq!(p.syscall(n32, [args[0] as u32, args[1] as u32, args[2] as u32, args[3] as u32, args[4] as u32, 0]), ENOENT, "{n32} {dir}");
                if n64 == 0 { continue; } // newfstatat converts its answer, which this stand-in does not
                assert_eq!(p.syscall64(n64, [args[0], args[1], args[2], args[3], args[4], 0]), i64::from(ENOENT), "{n64} {dir}");
            }
        }
        // AArch64's own chdir and truncate.
        for n in [49, 45] {
            assert_eq!(p.syscall64(n, [u64::from(none), 0, 0, 0, 0, 0]), i64::from(ENOENT), "{n}");
        }
        assert_eq!(p.stat("."), Ok(0), "still in {folder}");
        assert_eq!(p.stat(folder), Ok(0));
    }
    assert_eq!(p.read_file("/data/csig/in/x"), Ok(b"x".to_vec()));
}

#[test]
fn a_working_directory_follows_its_folder_when_that_is_renamed() {
    // mkdir a; cd a/in; mv a b; touch x; mkdir a: x is in b/in.
    let (mut w, i) = phone();
    let mut p = w.app(i);
    for dir in ["/data/csig", "/data/csig/a", "/data/csig/a/in", "/data/csig/ab"] {
        assert_eq!(p.mkdir(dir), Ok(0), "{dir}");
    }
    let cd = p.string(0, "/data/csig/a/in");
    assert_eq!(p.syscall(12, [cd, 0, 0, 0, 0, 0]), 0);
    assert_eq!(p.rename("/data/csig/ab", "/data/csig/ac"), Ok(0), "another folder's name");
    assert_eq!(p.rename("../../a", "../../b"), Ok(0));
    assert_eq!(p.stat("."), Ok(0));
    assert_eq!(p.mkdir("/data/csig/a"), Ok(0));
    assert_eq!(p.write_file("x", b"x"), Ok(()));
    assert_eq!(p.read_file("/data/csig/b/in/x"), Ok(b"x".to_vec()));
}

#[test]
fn an_app_signals_itself_and_its_descendants_only() {
    // cproc: the kill rule, a child killed by a signal and its wait status.
    let (mut w, parent) = phone();
    let other = w.open_app("cproc");
    let home = w.rt.home.unwrap();
    let (other_pid, home_pid) = (w.app(other).pid(), w.app(home).pid());
    w.front(Some(parent));
    let child = w.fork(parent);
    let grandchild = w.fork(child);
    let (child_pid, grandchild_pid, parent_pid) = (w.app(child).pid(), w.app(grandchild).pid(), w.app(parent).pid());
    // Another app, Home, a pid nobody has, its own parent: refused.
    assert_eq!(w.app(parent).kill(other_pid as i32, 15), Err(EPERM));
    assert_eq!(w.app(parent).kill(home_pid as i32, SIGKILL), Err(EPERM));
    assert_eq!(w.app(parent).kill(9999, 15), Err(ESRCH));
    assert_eq!(w.app(child).kill(parent_pid as i32, 15), Err(EPERM));
    assert_eq!(w.app(other).kill(-1, SIGKILL), Err(ESRCH), "kill(-1) reaches only its own descendants: none");
    assert!(w.running(other) && w.running(home) && w.running(parent));
    // Signal 0 only asks.
    assert_eq!(w.app(parent).kill(grandchild_pid as i32, 0), Ok(0));
    // A handled signal runs the child's handler; a fatal one ends it and the
    // parent finds the wait status.
    assert_eq!(w.app(child).sigaction(10, HANDLER, 0), Ok(0));
    assert_eq!(w.app(parent).kill(child_pid as i32, 10), Ok(0));
    assert_eq!(w.app(child).delivered(), [(10, HANDLER)]);
    assert_eq!(w.app(child).kill(grandchild_pid as i32, 15), Ok(0));
    assert!(!w.running(grandchild));
    let zombies = w.rt.apps[child].as_ref().unwrap().sig.children.clone();
    assert_eq!(zombies.len(), 1);
    assert_eq!(signal::child_code(zombies[0].status.unwrap()), (signal::CLD_KILLED, 15));
    assert_eq!(signal::wait_pick(&zombies, -1, child_pid, signal::WEXITED), Ok(Some((0, 15))));
    assert_eq!(signal::wait_pick(&[], -1, child_pid, signal::WEXITED), Err(()), "ECHILD");
    // SIGKILL ends a child whatever it handles.
    assert_eq!(w.app(child).sigaction(15, HANDLER, 0), Ok(0));
    assert_eq!(w.app(parent).kill(child_pid as i32, SIGKILL), Ok(0));
    assert!(!w.running(child));
    assert_eq!(w.logged(&format!("csig (pid {child_pid}) killed by signal 9")), 1);
}

#[test]
fn a_stopped_child_waits_for_sigcont_and_its_parent_hears_each_change_once() {
    // What a shell does with a job (jobtest against real Linux has the calls
    // that waited and SIGCHLD; targets/qemu64/test-apps/abi64 the threads).
    let (mut w, shell) = phone();
    let job = w.fork(shell);
    let pid = w.app(job).pid();
    w.rt.apps[job].as_mut().unwrap().sig.kin.group = pid; // setpgid, as a shell makes a job
    let any = signal::WUNTRACED | signal::WCONTINUED;
    assert_eq!(w.app(shell).wait4(-1, any), Ok((0, 0)));
    assert_eq!(w.app(shell).kill(pid as i32, SIGTSTP), Ok(0));
    assert_eq!(w.app(shell).wait4(-1, 0), Ok((0, 0)), "not asked for");
    assert_eq!(w.app(shell).wait4(pid as i32, any), Ok((pid, SIGTSTP << 8 | 0x7f)));
    assert_eq!(w.app(shell).wait4(pid as i32, any), Ok((0, 0)), "once");
    // Its signals wait for it, and neither the front nor a thaw lets it go on.
    assert_eq!(w.app(job).sigaction(10, HANDLER, 0), Ok(0));
    assert_eq!(w.app(shell).kill(pid as i32, 10), Ok(0));
    w.front(None);
    w.advance_secs(20);
    assert_eq!(w.state(job), State::Frozen);
    w.front(Some(shell));
    w.advance_secs(1);
    assert_eq!(w.state(job), State::Visible);
    assert_eq!((w.app(job).delivered(), w.running(job)), (vec![], true));
    assert_eq!(w.app(shell).kill(pid as i32, SIGCONT), Ok(0));
    assert_eq!(w.app(job).delivered(), [(10, HANDLER)]);
    assert_eq!(w.app(shell).wait4(-1, any), Ok((pid, 0xffff)));
    // A group without a shell above it: only SIGSTOP stops its members.
    let (top, alone) = (w.app(shell).pid(), w.fork(job));
    let alone_pid = w.app(alone).pid();
    w.rt.apps[alone].as_mut().unwrap().sig.kin = signal::Kin { group: alone_pid, session: alone_pid, ..Default::default() }; // setsid
    assert_eq!(w.app(shell).kill(alone_pid as i32, SIGTSTP), Ok(0));
    assert_eq!(w.app(job).wait4(-1, any), Ok((0, 0)));
    assert_eq!(w.app(shell).kill(top as i32, SIGTSTP), Ok(0), "the shell itself, too");
    assert!(w.rt.apps[shell].as_ref().unwrap().sig.stopped.is_none());
    assert_eq!(w.app(shell).kill(alone_pid as i32, SIGSTOP), Ok(0));
    assert_eq!(w.app(job).wait4(-1, any), Ok((alone_pid, SIGSTOP << 8 | 0x7f)));
    // SIGTERM ends a stopped one when it goes on, SIGKILL at once.
    assert_eq!(w.app(shell).kill(alone_pid as i32, 15), Ok(0));
    assert!(w.running(alone));
    assert_eq!(w.app(shell).kill(alone_pid as i32, SIGCONT), Ok(0));
    assert_eq!(w.app(job).wait4(-1, any), Ok((alone_pid, 15)));
    assert_eq!(w.app(shell).kill(pid as i32, SIGSTOP), Ok(0));
    assert_eq!(w.app(shell).kill(pid as i32, SIGKILL), Ok(0));
    assert_eq!(w.app(shell).wait4(-1, any), Ok((pid, SIGKILL)));
    assert_eq!(w.app(shell).wait4(-1, any), Err(ECHILD));
}

#[test]
fn an_image_the_loader_refuses_does_not_start_and_the_caller_lives() {
    // charden: execve of a refused image fails with the caller alive.
    let rwx = elf(2, 0x20000, &[(0x20000, vec![0x22; 0x100], 0x100, 7)]);
    let mut w = World::boot(Image::new().app("charden", "").file("/apps/bad", &rwx).file("/apps/notelf", b"plain text"));
    let i = w.open_app("charden");
    let apps = w.rt.apps.iter().flatten().count();
    let free = w.rt.pool.available();
    for bad in ["/apps/bad", "/apps/notelf", "/apps/missing"] {
        assert!(w.start(bad, Some(i)).is_err(), "{bad}");
    }
    assert!(w.running(i));
    assert_eq!(w.rt.apps.iter().flatten().count(), apps);
    assert_eq!(w.rt.pool.available(), free, "a refused program leaves no pages behind");
}

#[test]
fn limits_from_signal_rs_hold_where_the_runtime_applies_them() {
    // charden: a 1 us timer fires at most once a millisecond; 64 zombies at
    // most; a "#!" line that names nothing is refused.
    assert_eq!(signal::timer_ns(1_000), signal::TIMER_MIN);
    assert_eq!(signal::timer_ns(5_000_000), 5_000_000);
    let kids: Vec<signal::Child> = (0..signal::MAX_CHILDREN as u32).map(|pid| signal::Child { pid, status: Some(0), exit_signal: 17, group: 0, session: 0, change: None }).collect();
    assert!(!signal::room_for_child(&kids) && signal::room_for_child(&kids[1..]));
    assert_eq!(signal::shebang(b"#!/bin/python3 -u\nprint(1)\n"), Some(Ok(("/bin/python3", Some("-u")))));
    assert_eq!(signal::shebang(b"#! \n"), Some(Err(())));
    // An unaligned LDRD is SIGBUS BUS_ADRALN: the fault status says so.
    assert!(signal::alignment_fault(0x001) && !signal::alignment_fault(0x805));
}

#[test]
fn a_hidden_interpreter_answers_like_a_missing_one() {
    // charden: a script whose "#!" names a file the app may not see is
    // ENOENT, the same as one that does not exist (manifest.rs path_allowed
    // on the interpreter, syscall.rs execve).
    let mut w = World::boot(Image::new().app("charden", "").app("victim", ""));
    let victim = w.open_app("victim");
    w.app(victim).write_file("/data/victim", b"\x7fELF").unwrap();
    let i = w.open_app("charden");
    for (script, interp) in [(&b"#!/data/victim\n"[..], "/data/victim"), (&b"#!/data/nothing\n"[..], "/data/nothing")] {
        let (interpreter, _) = signal::shebang(script).unwrap().unwrap();
        assert_eq!(interpreter, interp);
        assert_eq!(w.rt.path_allowed(i, interpreter, false), Err(ENOENT), "{interp}");
    }
}

#[test]
fn an_aarch64_program_meets_the_same_policy_through_its_own_numbers() {
    // The 64-bit runtime translates AArch64 numbers to the one numbering its
    // dispatch, policy and Shield hooks know (runtime/arch `internal_call`):
    // the same app gets the same answers by either ABI.
    use crate::open::syscall::{EACCES, ENOENT, ENOSYS, O_RDWR, AT_FDCWD};
    let mut w = World::boot(Image::new().app("probe", ""));
    let i = w.open_app("probe");
    let mut p = w.app(i);
    let mic = u64::from(p.string(0, "/dev/violet/mic"));
    let at = AT_FDCWD as i64 as u64;
    // openat is 56 on AArch64 (322 on AArch32).
    assert_eq!(p.syscall64(56, [at, mic, u64::from(O_RDWR), 0, 0, 0]), i64::from(EACCES), "no capability, as by AArch32 numbers");
    let none = u64::from(p.string(64, "/dev/violet/nothing"));
    assert_eq!(p.syscall64(56, [at, none, u64::from(O_RDWR), 0, 0, 0]), i64::from(ENOENT));
    let screen = u64::from(p.string(128, "/dev/violet/screen"));
    let fd = p.syscall64(56, [at, screen, u64::from(O_RDWR), 0, 0, 0]);
    assert!(fd >= 0, "{fd}");
    // socket is 198 on AArch64 (281 on AArch32): refused without the capability.
    assert_eq!(p.syscall64(198, [2, 1, 0, 0, 0, 0]), i64::from(EACCES));
    // 57 close; 63 is read on AArch64, never AArch32's dup2 (63).
    assert_eq!(p.syscall64(57, [fd as u64, 0, 0, 0, 0, 0]), 0);
    assert_eq!(p.syscall64(57, [fd as u64, 0, 0, 0, 0, 0]), i64::from(crate::open::syscall::EBADF));
    // AArch32-only calls and private numbers are not reachable by number.
    for n in [5u64, 2, 0xf_0000, 1000] {
        assert_eq!(p.syscall64(n, [0; 6]), i64::from(ENOSYS), "{n:#x}");
    }
    // A pointer above 4 GiB cannot be cut to a low address on its way in.
    assert_eq!(p.syscall64(56, [at, 1 << 32 | mic, u64::from(O_RDWR), 0, 0, 0]), i64::from(crate::open::syscall::EFAULT));
    // Nor can a sign-extended (kernel-half) one alias the app's own memory.
    let kernel_half = 0xffff_ffff_0000_0000 | mic;
    assert_eq!(p.syscall64(56, [at, kernel_half, u64::from(O_RDWR), 0, 0, 0]), i64::from(crate::open::syscall::EFAULT));
    // An error stays an error in x0 when it equals the narrowed fd the call
    // passed: close(0xfffffff7) is EBADF (-9), not 4294967287.
    assert_eq!(p.syscall64(57, [0xffff_fff7, 0, 0, 0, 0, 0]), i64::from(crate::open::syscall::EBADF));
    assert_eq!(p.syscall64(63, [0xffff_fff7, u64::from(mic), 4, 0, 0, 0]), i64::from(crate::open::syscall::EBADF));
    assert!(w.running(i));
}

#[test]
fn a_file_of_the_apps_own_looks_private_to_it() {
    // Programs that keep keys (ssh, gpg, fx) refuse a folder that group or others can read.
    let st = |mode| fs::Stat { mode, size: 0, mtime: 0, inode: 1, rdev: 0 };
    assert_eq!(fs::private("/data/notes/key", st(0o100644)).mode, 0o100600);
    assert_eq!(fs::private("/data/notes/.fx", st(0o040755)).mode, 0o040700);
    for shared in ["/apps/notes/main", "/data", "/etc/hosts"] {
        assert_eq!(fs::private(shared, st(0o100644)).mode, 0o100644, "{shared}");
    }
}
