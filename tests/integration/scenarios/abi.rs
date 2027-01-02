//! The Linux ABI rules that join signal.rs, elf.rs, procmgr.rs and the
//! policy: what targets/qemu/test_abi.py's cfault, part of csig, cproc and
//! charden checked. Register state on delivery, the signal frame on a real
//! stack, VFP and Thumb state, SA_RESTART, timers firing, fork and execve
//! need the real kernel: targets/qemu/test_system.py still runs the C, Rust
//! and Go programs for those.
use crate::open::front::Touched;
use crate::open::signal::{self, SEGV_ACCERR, SEGV_MAPERR, SIGKILL, SIGSEGV, SIGSTOP};
use crate::open::vma::Access::{Read, Write};
use crate::world::*;

const CODE: u32 = 0x20d90;
const HANDLER: u32 = 0x21000;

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
    assert_eq!(signal::wait_pick(&zombies, -1, child_pid, false), Ok(Some(0)));
    assert_eq!(signal::wait_pick(&[], -1, child_pid, false), Err(()), "ECHILD");
    // SIGKILL ends a child whatever it handles.
    assert_eq!(w.app(child).sigaction(15, HANDLER, 0), Ok(0));
    assert_eq!(w.app(parent).kill(child_pid as i32, SIGKILL), Ok(0));
    assert!(!w.running(child));
    assert_eq!(w.logged(&format!("csig (pid {child_pid}) killed by signal 9")), 1);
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
    let kids: Vec<signal::Child> = (0..signal::MAX_CHILDREN as u32).map(|pid| signal::Child { pid, status: Some(0), exit_signal: 17, other: false }).collect();
    assert!(!signal::room_for_child(&kids) && signal::room_for_child(&kids[1..]));
    assert_eq!(signal::shebang(b"#!/bin/python3 -u\nprint(1)\n"), Some(Ok(("/bin/python3", Some("-u")))));
    assert_eq!(signal::shebang(b"#! \n"), Some(Err(())));
    // An unaligned LDRD is SIGBUS BUS_ADRALN: the fault status says so.
    assert!(signal::alignment_fault(0x001) && !signal::alignment_fault(0x805));
}

#[test]
fn a_hidden_interpreter_answers_like_a_missing_one() {
    // charden: a script whose "#!" names a file the app may not see is
    // ENOENT, the same as one that does not exist (manifest.rs `see`
    // on the interpreter, syscall.rs execve).
    let mut w = World::boot(Image::new().app("charden", "").app("victim", ""));
    let victim = w.open_app("victim");
    w.app(victim).write_file("/data/victim", b"\x7fELF").unwrap();
    let i = w.open_app("charden");
    for (script, interp) in [(&b"#!/data/victim\n"[..], "/data/victim"), (&b"#!/data/nothing\n"[..], "/data/nothing")] {
        let (interpreter, _) = signal::shebang(script).unwrap().unwrap();
        assert_eq!(interpreter, interp);
        assert_eq!(w.rt.see(i, interpreter).err(), Some(ENOENT), "{interp}");
    }
}

#[test]
fn the_interval_timer_is_an_aarch32_record_and_an_aarch64_program_has_none() {
    // decode.rs `itimerval` and `put_itimerval` hold the AArch32 record only
    // (four 32-bit words). An AArch64 program's record (four 64-bit fields)
    // never reaches them: enter64.rs `translate` answers its getitimer (102)
    // and setitimer (103) ENOSYS, before the dispatch. (The dispatch of the
    // AArch32 numbers 104 and 105 is syscall.rs `itimer`, which the host
    // does not build.)
    use crate::open::arch::enter64::{translate, unconverted, Entry};
    use crate::open::decode;
    use crate::open::syscall::ENOSYS;
    const S: u64 = 1_000_000_000;
    let le = |words: [u32; 4]| -> Vec<u8> { words.iter().flat_map(|w| w.to_le_bytes()).collect() };
    // The AArch32 record: every 1 s, first in 5.25 s. What is written back reads as it was.
    assert_eq!(decode::itimerval(&le([1, 0, 5, 250_000])), Some((S, 5 * S + 250_000_000)));
    assert_eq!(decode::put_itimerval(S, 5 * S + 250_000_000)[..], le([1, 0, 5, 250_000])[..]);
    // By the AArch64 numbers, with any arguments: answered, never dispatched.
    let mut w = World::boot(Image::new().app("probe", ""));
    let i = w.open_app("probe");
    let mut p = w.app(i);
    let (new, old) = (p.string(0x100, ""), p.string(0x200, ""));
    let mut record = [0u8; 32];
    record[..8].copy_from_slice(&1u64.to_le_bytes());
    record[16..24].copy_from_slice(&5u64.to_le_bytes());
    p.write_mem(new, &record);
    p.write_mem(old, &[0xaa; 32]);
    for (n, a) in [(103u64, [0, u64::from(new), u64::from(old), 0, 0, 0]), (102, [0, u64::from(old), 0, 0, 0, 0])] {
        assert_eq!(translate(n, a), Entry::Answer(ENOSYS), "{n}");
        assert!(unconverted(n), "{n}: named as a call whose structures nothing converts");
        assert_eq!(p.syscall64(n, a), i64::from(ENOSYS), "{n}");
    }
    assert_eq!(p.read_mem(old, 32), [0xaa; 32], "nothing is written in another layout");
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

/// The API level (abi.rs `API_LEVEL`): any app reads it from /dev/violet/sys,
/// and an app whose manifest asks for a higher one ("min-api:") is not started.
#[test]
fn an_app_that_needs_a_newer_system_is_not_started() {
    use crate::open::abi::API_LEVEL;
    let newer = format!("min-api: {}\n", API_LEVEL + 1);
    let mut w = World::boot(Image::new().app("fits", &format!("min-api: {API_LEVEL}\n")).app("plain", "").app("newer", &newer));
    let fits = w.open_app("fits");
    assert_eq!(w.app(fits).sys("api"), format!("level={API_LEVEL}"));
    w.open_app("plain");
    let refused = w.start("/apps/newer", None).unwrap_err();
    assert_eq!(refused, format!("/apps/newer needs API level {}; this system has {API_LEVEL}", API_LEVEL + 1));
}
