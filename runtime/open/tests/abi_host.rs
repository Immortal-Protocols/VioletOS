//! Host tests for the Linux ABI pieces of the Open Runtime that have no
//! kernel calls: signal.rs (dispositions, masks, queues, the rt_sigframe
//! layout, the signal gate's offsets, timers, wait statuses, the kill rule,
//! "#!" lines), procfs.rs (/proc's texts and the book of processor time),
//! select.rs (select's sets), epoll.rs (what epoll says when), rights.rs
//! (descriptors on their way) and elf.rs (the loader's header checks,
//! PT_INTERP). Run by
//! `make test-unit`:
//!     rustc --edition=2021 --test -O runtime/open/tests/abi_host.rs -o build/tests/abi/host
#![allow(dead_code)]
extern crate alloc;

#[path = "../signal.rs"]
mod signal;
#[path = "../procfs.rs"]
mod procfs;
#[path = "../select.rs"]
mod select;
#[path = "../epoll.rs"]
mod epoll;
#[path = "../rights.rs"]
mod rights;
#[path = "../elf.rs"]
mod elf;
#[path = "../vma.rs"]
mod vma;
#[path = "../cmsg.rs"]
mod cmsg;

use signal::*;

fn word(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

#[test]
fn dispositions_follow_linux() {
    let dfl = Action::default();
    let ign = Action { handler: SIG_IGN, ..dfl };
    let caught = Action { handler: 0x1000, ..dfl };
    assert_eq!(disposition(&dfl, SIGCHLD), Disposition::Ignore);
    assert_eq!(disposition(&dfl, 23), Disposition::Ignore); // SIGURG
    assert_eq!(disposition(&dfl, 28), Disposition::Ignore); // SIGWINCH
    assert_eq!(disposition(&dfl, SIGSEGV), Disposition::Terminate { core: true });
    assert_eq!(disposition(&dfl, 15), Disposition::Terminate { core: false });
    assert_eq!(disposition(&dfl, 34), Disposition::Terminate { core: false }); // real-time
    assert_eq!(disposition(&dfl, 20), Disposition::Stop);
    assert_eq!(disposition(&ign, 15), Disposition::Ignore);
    assert_eq!(disposition(&caught, 10), Disposition::Handle);
    // SIGKILL and SIGSTOP cannot be caught or ignored, whatever the table says.
    assert_eq!(disposition(&caught, SIGKILL), Disposition::Terminate { core: false });
    assert_eq!(disposition(&ign, SIGSTOP), Disposition::Stop);
}

#[test]
fn masks_never_hold_kill_or_stop() {
    assert_eq!(bit(1), 1);
    assert_eq!(bit(64), 1 << 63);
    assert_eq!(bit(0), 0);
    assert_eq!(bit(65), 0);
    let all = u64::MAX;
    assert_eq!(mask_change(0, 0, all).unwrap() & UNBLOCKABLE, 0);
    assert_eq!(mask_change(all & !UNBLOCKABLE, 1, bit(10)).unwrap(), all & !UNBLOCKABLE & !bit(10));
    assert_eq!(mask_change(bit(3), 2, bit(5)).unwrap(), bit(5));
    assert_eq!(mask_change(0, 3, 0), None);
    let a = Action { handler: 0x1000, mask: bit(12) | bit(SIGKILL), ..Default::default() };
    assert_eq!(handler_mask(bit(2), &a, 10), bit(2) | bit(12) | bit(10));
    let nodefer = Action { flags: SA_NODEFER, ..a };
    assert_eq!(handler_mask(0, &nodefer, 10), bit(12));
    let t: Thread<()> = Thread::new(u64::MAX);
    assert_eq!(t.blocked & UNBLOCKABLE, 0);
}

#[test]
fn queues_hold_standard_signals_once_and_faults_first() {
    let mut q = Vec::new();
    let i = |signo| Info { signo, ..Default::default() };
    assert!(queue(&mut q, i(10)));
    assert!(!queue(&mut q, i(10)), "a standard signal is pending at most once");
    assert!(queue(&mut q, i(40)));
    assert!(queue(&mut q, i(40)), "real-time signals queue");
    assert!(queue(&mut q, i(2)));
    assert!(queue(&mut q, i(SIGSEGV)));
    assert!(!queue(&mut q, i(0)) && !queue(&mut q, i(65)));
    assert_eq!(set_of(&q), bit(10) | bit(40) | bit(2) | bit(SIGSEGV));
    // A fault goes before lower numbers; then the lowest; blocked ones wait.
    assert_eq!(take(&mut q, u64::MAX).unwrap().signo, SIGSEGV);
    assert_eq!(take(&mut q, !bit(2)).unwrap().signo, 10);
    assert_eq!(take(&mut q, u64::MAX).unwrap().signo, 2);
    assert_eq!(take(&mut q, u64::MAX).unwrap().signo, 40);
    assert_eq!(take(&mut q, u64::MAX).unwrap().signo, 40);
    assert_eq!(take(&mut q, u64::MAX), None);
    for _ in 0..100 {
        queue(&mut q, i(50));
    }
    assert_eq!(q.len(), 64, "the queue is bounded");
}

#[test]
fn ignoring_a_signal_discards_it() {
    let mut p: Proc<u32> = Proc::new(1);
    queue(&mut p.pending, Info { signo: 10, ..Default::default() });
    p.set_action(10, Action { handler: 0x1000, ..Default::default() });
    assert_eq!(p.pending.len(), 1);
    p.set_action(10, Action { handler: SIG_IGN, ..Default::default() });
    assert!(p.pending.is_empty());
    p.set_action(12, Action { handler: 0x2000, mask: u64::MAX, ..Default::default() });
    assert_eq!(p.action(12).mask & UNBLOCKABLE, 0);
    assert_eq!(p.action(0), Action::default());
    assert_eq!(p.action(99), Action::default());
}

#[test]
fn exec_and_fork_keep_what_linux_keeps() {
    let mut p: Proc<u32> = Proc::new(7);
    p.set_action(10, Action { handler: 0x1000, flags: SA_RESTART, ..Default::default() });
    p.set_action(13, Action { handler: SIG_IGN, ..Default::default() });
    p.timers.push(Timer { id: 0, at: 5, ..Default::default() });
    p.timers.push(Timer { id: ITIMER, at: 9, ..Default::default() });
    p.cloexec.push(3);
    p.children.push(Child { pid: 200, status: None, exit_signal: SIGCHLD, group: 100, session: 100, change: None, ran: [0; 2] });
    queue(&mut p.pending, Info { signo: 12, ..Default::default() });
    let child = p.fork_copy(100);
    assert_eq!(child.ppid, 100);
    assert_eq!(child.action(10).handler, 0x1000);
    assert!(child.pending.is_empty() && child.children.is_empty() && child.timers.is_empty());
    assert_eq!(child.cloexec, vec![3]);
    p.exec_reset();
    assert_eq!(p.action(10), Action::default(), "caught signals go back to the default");
    assert_eq!(p.action(13).handler, SIG_IGN, "ignored ones stay ignored");
    assert_eq!(p.timers.len(), 1);
    assert_eq!(p.timers[0].id, ITIMER, "the interval timer survives exec");
    assert_eq!(p.pending.len(), 1);
    assert_eq!(p.children.len(), 1);
    assert!(p.cloexec.is_empty());
}

#[test]
fn frame_layout_matches_linux_arm() {
    // Offsets from arch/arm/include/asm/ucontext.h and uapi/asm/sigcontext.h:
    // rt_sigframe { siginfo (128); ucontext { uc_flags, uc_link, uc_stack (12),
    // sigcontext (21 words), uc_sigmask (8 + 120 unused), uc_regspace[128] } (744); retcode[4] }.
    assert_eq!(FRAME, 128 + 744 + 16);
    assert_eq!(MCONTEXT, 128 + 20);
    assert_eq!(R0, MCONTEXT + 12);
    assert_eq!(SIGMASK, 128 + 20 + 21 * 4);
    assert_eq!(VFP, 128 + 232);
    assert_eq!(VFP_SIZE, 4 + 4 + 264 + 12 + 4); // vfp_sigframe, aligned to 8
    let ctx = Context { r: core::array::from_fn(|k| 0x100 + k as u32), sp: 0xbeef_0000, lr: 0x1234, pc: 0x5678, cpsr: 0x6000_0010 };
    let info = Info { signo: 11, code: SEGV_MAPERR, a: 0xdead_0000, b: 0, c: 0 };
    let alt = AltStack { sp: 0x7000_0000, size: 0x10000, flags: 0 };
    let mask = bit(10) | bit(40);
    let trap = Trap { no: 14, error: 0x805, addr: 0xdead_0000 };
    let f = encode(&ctx, &info, mask, &alt, &trap);
    assert_eq!(f.len(), FRAME as usize);
    assert_eq!((word(&f, 0), word(&f, 8), word(&f, 12)), (11, SEGV_MAPERR as u32, 0xdead_0000));
    assert_eq!((word(&f, 136), word(&f, 140), word(&f, 144)), (0x7000_0000, 0, 0x10000));
    assert_eq!((word(&f, 148), word(&f, 152), word(&f, 156)), (14, 0x805, mask as u32));
    assert_eq!(word(&f, 160), 0x100); // arm_r0
    assert_eq!(word(&f, 192), 0x108); // arm_r8, where the gate stores r8-r12
    assert_eq!(word(&f, 204), 0x10b); // arm_fp
    assert_eq!(word(&f, 212), 0xbeef_0000); // arm_sp
    assert_eq!(word(&f, 216), 0x1234); // arm_lr
    assert_eq!(word(&f, 220), 0x5678); // arm_pc
    assert_eq!(word(&f, 224), 0x6000_0010); // arm_cpsr
    assert_eq!(word(&f, 228), 0xdead_0000); // fault_address
    assert_eq!((word(&f, 232), word(&f, 236)), (mask as u32, (mask >> 32) as u32));
    assert_eq!((word(&f, 360), word(&f, 364)), (VFP_MAGIC, VFP_SIZE));
    assert_eq!(word(&f, 360 + VFP_SIZE as usize), 0, "the register space ends with a zero magic");
    let (back, m, a) = decode(&f[UC..]).unwrap();
    assert_eq!(back, ctx);
    assert_eq!(m, mask);
    assert_eq!(a, alt);
    // A handler cannot unblock SIGKILL through the saved mask either.
    let mut edited = f.clone();
    edited[SIGMASK..SIGMASK + 8].copy_from_slice(&u64::MAX.to_le_bytes());
    assert_eq!(decode(&edited[UC..]).unwrap().1, !UNBLOCKABLE);
    assert!(decode(&f[UC..UC + 50]).is_none());
}

/// Decode an ARM data-processing immediate ("add r4, sp, #imm").
fn arm_imm(w: u32) -> u32 {
    (w & 0xff).rotate_right(2 * ((w >> 8) & 0xf))
}

#[test]
fn gate_offsets_match_the_frame() {
    assert_eq!(GATE[0] & 0xffff_f000, 0xe28d_4000); // add r4, sp, #imm
    assert_eq!(arm_imm(GATE[0]) as usize, R8);
    assert_eq!(arm_imm(GATE[13]) as usize, R8);
    assert_eq!(arm_imm(GATE[2]) as usize, VFP + 8, "d0 is after the magic and size words");
    assert_eq!(arm_imm(GATE[8]) as usize, VFP + 8);
    assert_eq!(GATE[1], 0xe884_1f00); // stm r4, {r8-r12}
    assert_eq!(GATE[14], 0xe894_1f00); // ldm r4, {r8-r12}
    // vstmia/vldmia r4! of 16 doubles each: 32 doubles, then fpscr at VFP + 8 + 256.
    assert_eq!(GATE[3] & 0xff, 32);
    assert_eq!(GATE[4] & 0xff, 32);
    assert_eq!(GATE[7], 0xe12f_ff33); // blx r3
    assert_eq!(GATE[15], 0xe3a0_70ad); // mov r7, #173: rt_sigreturn
    assert_eq!(GATE[16], 0xef00_0000);
    assert!(GATE_OFFSET as usize + 4 * GATE.len() <= 0x10000);
    // The trampolines (8 bytes a thread) stop below the gate, with room for every thread.
    assert!(GATE_OFFSET / 8 >= 254);
    // The fpscr word sits inside the VFP block.
    assert!(8 + 256 + 4 <= VFP_SIZE as usize);
}

#[test]
fn sigreturn_and_sigaltstack_change_the_alternate_stack_by_one_rule() {
    // A handler that edits uc_stack changes the thread's alternate stack on
    // return (Linux restore_altstack), by sigaltstack's own rules.
    let alt = AltStack { sp: 0x7000_0000, size: 0x4000, flags: 0 };
    let new = AltStack { sp: 0x6000_0000, size: 0x8000, flags: 0 };
    assert_eq!(alt_change(alt, 0xbe00_0000, 0x6000_0000, 0, 0x8000), Ok(new));
    assert_eq!(alt_change(alt, 0xbe00_0000, 0, SS_DISABLE, 0), Ok(AltStack::default()));
    // uc_stack as written (SS_ONSTACK reported): the same stack.
    assert_eq!(alt_change(alt, 0xbe00_0000, 0x7000_0000, SS_ONSTACK, 0x4000), Ok(alt));
    // Still on it: refused (sigreturn leaves it as it was).
    assert_eq!(alt_change(alt, 0x7000_1000, 0, SS_DISABLE, 0), Err(-1));
    assert_eq!(alt_change(alt, 0xbe00_0000, 0x6000_0000, 0, 256), Err(-12));
    assert_eq!(alt_change(alt, 0xbe00_0000, 0x6000_0000, 8, 0x8000), Err(-22));
    // A stack above 4 GiB is an AArch64 app's (vma::Layout64); one that wraps is EFAULT.
    assert_eq!(alt_change(alt, 0xbe00_0000, 1 << 32, 0, 0x8000), Ok(AltStack { sp: 1 << 32, size: 0x8000, flags: 0 }));
    assert_eq!(alt_change(alt, 0xbe00_0000, u64::MAX - 0x100, 0, 0x8000), Err(-14));
}

#[test]
fn frames_go_on_the_right_stack() {
    let alt = AltStack { sp: 0x7000_0000, size: 0x4000, flags: 0 };
    // No SA_ONSTACK: below sp, 8-byte aligned.
    assert_eq!(place(0xbe00_0104, &alt, false), Some((0xbe00_0104 - FRAME as u64) & !7));
    // SA_ONSTACK: at the top of the alternate stack.
    let f = place(0xbe00_0000, &alt, true).unwrap();
    assert_eq!(f, (0x7000_4000 - FRAME as u64) & !7);
    assert!(alt.on(f));
    // Already on it (a nested signal): below the current sp.
    assert_eq!(place(0x7000_2000, &alt, true), Some((0x7000_2000 - FRAME as u64) & !7));
    // Overflowing the alternate stack is refused.
    assert_eq!(place(0x7000_0100, &alt, true), None);
    let tiny = AltStack { sp: 0x7000_0000, size: 256, flags: 0 };
    assert_eq!(place(0xbe00_0000, &tiny, true), None);
    // Disabled: the normal stack.
    let off = AltStack::default();
    assert_eq!(place(0xbe00_0000, &off, true), Some((0xbe00_0000 - FRAME as u64) & !7));
    assert_eq!(place(100, &off, false), None, "no wrap below zero");
    assert_eq!(off.report(0), SS_DISABLE);
    assert_eq!(alt.report(0x7000_1000), SS_ONSTACK);
    assert_eq!(alt.report(0xbe00_0000), 0);
}

#[test]
fn async_delivery_waits_for_it_and_ge_state() {
    assert!(async_ok(0x6000_0010)); // ARM, flags only
    assert!(async_ok(0x0000_0030)); // Thumb, outside an IT block
    assert!(!async_ok(0x0000_0430)); // Thumb inside an IT block (IT[2] set)
    assert!(!async_ok(0x0200_0030)); // IT[0]
    assert!(!async_ok(0x0001_0010)); // GE set (lost by a register write)
    assert_eq!(user_cpsr(0xf800_00ff), 0xf800_0010);
    assert!(thumb(0x30) && !thumb(0x10));
}

#[test]
fn a_wait_with_its_own_mask_lets_a_blocked_signal_in() {
    // A server keeps SIGCHLD blocked and opens it for ppoll alone.
    let own = bit(SIGCHLD) | bit(15);
    let mut t: Thread<()> = Thread::new(own);
    queue(&mut t.pending, Info { signo: SIGCHLD, ..Default::default() });
    assert_eq!(pick(&t.pending, !t.blocked), None);
    t.wait_with(bit(15) | bit(SIGKILL));
    assert_eq!(pick(&t.pending, !t.blocked), Some(0), "it ends the wait");
    assert_eq!(t.blocked & bit(SIGKILL), 0);
    // A handler's frame has the thread's own mask to restore (syscall.rs `frame`);
    // with none, the end of the call does.
    assert_eq!(t.suspend_mask, Some(own));
    t.waited();
    assert_eq!((t.blocked, t.suspend_mask), (own, None));
    // A call that brought no mask changes none.
    t.waited();
    assert_eq!(t.blocked, own);
}

#[test]
fn restart_rules() {
    let restarts = |nr, flags| restarts(&[0, 0, 0, 0, 0, 0, 0, nr, 0, 0, 0, 0, 0], flags);
    assert!(restarts(3, SA_RESTART)); // read
    assert!(restarts(114, SA_RESTART)); // wait4
    assert!(restarts(240, SA_RESTART)); // futex
    assert!(!restarts(3, 0), "without SA_RESTART: EINTR");
    for never in [168, 336, 414, 142, 252, 346, 162, 265, 407, 179, 29, 177, 283] {
        assert!(!restarts(never, SA_RESTART), "{never} never restarts");
    }
    // sem_timedwait: a timer with a handler would give it its second again and again.
    for futex in [240, 422] {
        assert!(!signal::restarts(&[0x1000, 128, 1, 0x7ff0, 0, 0, 0, futex, 0, 0, 0, 0, 0], SA_RESTART), "{futex} with a timeout");
    }
}

#[test]
fn timers_fire_and_count_overruns() {
    let mut t = Timer { id: 0, at: 1000, every: 0, sig: SIGALRM, ..Default::default() };
    assert!(!t.expire(999));
    assert_eq!(t.left(400), 600);
    assert!(t.expire(1000));
    assert_eq!(t.at, 0, "a one-shot timer disarms");
    assert!(!t.expire(5000));
    assert_eq!(t.left(5000), 0);
    let ms = TIMER_MIN;
    let mut p = Timer { id: 1, at: 10 * ms, every: ms, ..Default::default() };
    assert!(p.expire(10 * ms + 50));
    assert_eq!((p.at, p.overrun), (11 * ms, 0));
    assert!(p.expire(14 * ms + 200));
    assert_eq!((p.at, p.overrun), (15 * ms, 3));
    assert_eq!(soonest(&[t, p], 0), Some(15 * ms));
    assert_eq!(soonest(&[t], 0), None);
    assert_eq!(free_id(&[p]), Some(0));
    let full: Vec<Timer> = (0..32).map(|id| Timer { id, ..Default::default() }).collect();
    assert_eq!(free_id(&full), None);
}

#[test]
fn wait_statuses_and_matching() {
    assert_eq!(exited(7), 0x700);
    assert_eq!(exited(-1), 0xff00);
    assert_eq!(signaled(SIGSEGV, true), 0x8b);
    assert_eq!(signaled(9, false), 9);
    assert_eq!(child_code(exited(3)), (CLD_EXITED, 3));
    assert_eq!(child_code(signaled(9, false)), (CLD_KILLED, 9));
    assert_eq!(child_code(signaled(11, true)), (CLD_DUMPED, 11));
    let kids = [Child { pid: 201, status: None, exit_signal: SIGCHLD, group: 100, session: 100, change: None, ran: [0; 2] }, Child { pid: 202, status: Some(0x100), exit_signal: SIGCHLD, group: 100, session: 100, change: None, ran: [0; 2] }];
    let ended = |pid, group| wait_pick(&kids, pid, group, WEXITED);
    assert_eq!(ended(-1, 100), Ok(Some((1, 0x100))));
    assert_eq!(ended(201, 100), Ok(None));
    assert_eq!(ended(202, 100), Ok(Some((1, 0x100))));
    assert_eq!(ended(0, 100), Ok(Some((1, 0x100))));
    assert_eq!(ended(0, 7), Err(()), "children in another group");
    assert_eq!(ended(-100, 7), Ok(Some((1, 0x100))));
    assert_eq!(ended(300, 100), Err(()));
    assert_eq!(ended(-55, 100), Err(()));
    assert_eq!(wait_pick(&[], -1, 100, WEXITED), Err(()));
}

#[test]
fn a_wait_hears_of_stops_when_it_asks_for_them() {
    assert_eq!((stopped(SIGSTOP), stopped(20)), (0x137f, 0x147f));
    assert_eq!(child_code(stopped(20)), (CLD_STOPPED, 20));
    assert_eq!(child_code(CONTINUED), (CLD_CONTINUED, SIGCONT));
    let child = |pid, status, change| Child { pid, status, exit_signal: SIGCHLD, group: pid, session: 100, change, ran: [0; 2] };
    let kids = [child(201, None, None), child(202, None, Some(stopped(20))), child(203, None, Some(CONTINUED)), child(204, Some(exited(1)), None)];
    let pick = |pid, options| wait_pick(&kids, pid, 100, options);
    assert_eq!(pick(-1, WEXITED), Ok(Some((3, exited(1)))), "a plain wait hears only of ends");
    assert_eq!(pick(-1, WEXITED | WUNTRACED), Ok(Some((1, stopped(20)))));
    assert_eq!(pick(-1, WEXITED | WCONTINUED), Ok(Some((2, CONTINUED))));
    assert_eq!(pick(202, WEXITED | WCONTINUED), Ok(None), "stopped, and nobody asks");
    assert_eq!(pick(203, WUNTRACED), Ok(None));
    assert_eq!(pick(201, WUNTRACED | WCONTINUED), Ok(None), "it runs");
    assert_eq!(pick(204, WUNTRACED | WCONTINUED), Err(()), "it can never stop again");
    // wait4 always hears of ends; waitid must say what it wants, and may leave it as it was.
    assert_eq!(wait_options(0, false), Some(WEXITED));
    assert_eq!(wait_options(WNOHANG | WUNTRACED | WCONTINUED | 0x4000_0000, false), Some(0x4000_000f));
    assert_eq!((wait_options(WNOWAIT, false), wait_options(WEXITED, false), wait_options(0x40, false)), (None, None, None));
    assert_eq!(wait_options(WUNTRACED | WNOWAIT, true), Some(WUNTRACED | WNOWAIT));
    assert_eq!((wait_options(WNOHANG, true), wait_options(WNOWAIT, true), wait_options(WEXITED | 0x40, true)), (None, None, None));
}

#[test]
fn stop_signals_and_sigcont_take_each_other_away() {
    for sig in [SIGSTOP, 20, 21, 22] {
        assert_eq!(undoes(sig), bit(SIGCONT));
        assert!(undoes(SIGCONT) & bit(sig) != 0);
        assert_eq!(disposition(&Action::default(), sig), Disposition::Stop);
    }
    assert_eq!((undoes(SIGKILL), undoes(23), undoes(SIGCHLD), undoes(0)), (0, 0, 0, 0));
    assert_eq!(undoes(SIGCONT).count_ones(), 4);
    let handled = Action { handler: 0x1000, ..Default::default() };
    assert_eq!((disposition(&handled, 20), disposition(&handled, SIGSTOP)), (Disposition::Handle, Disposition::Stop));
    let mut p: Proc<u32> = Proc::new(7);
    p.stopped = Some(Stopped { sig: 20, since: 5, threads: Some(vec![0]) });
    assert_eq!(p.fork_copy(100).stopped, None);
}

#[test]
fn a_group_is_orphaned_without_a_parent_in_the_session() {
    let line = |pid, ppid, group, session| Process { pid, ppid, kin: Kin { group, session, ..Kin::default() } };
    // A shell (10) with a job (20, 21), and a command (30) in a session of its own.
    let shell = line(10, 1, 10, 10);
    let t = [shell, line(20, 10, 20, 10), line(21, 20, 20, 10), line(30, 10, 30, 30)];
    assert!(!orphaned(&t, 20), "the shell can let it go on");
    assert!(orphaned(&t, 10), "whoever started the shell is in no session with it");
    assert!(orphaned(&t, 30), "its parent is in another session");
    assert!(orphaned(&t[..3][1..], 20), "the shell has ended");
    // The shell ends: its job is left alone, by the parent it has now (0: none; 5: in another session).
    let child = |pid, group, session| Child { pid, status: None, exit_signal: SIGCHLD, group, session, change: None, ran: [0; 2] };
    let kids = [child(20, 20, 10), child(30, 30, 30), child(22, 20, 10), child(11, 10, 10)];
    assert_eq!(left_orphaned(&[line(20, 0, 20, 10), line(21, 20, 20, 10)], &shell, &kids), vec![20], "once, and not 30's: it was alone before");
    assert_eq!(left_orphaned(&[line(5, 0, 5, 5), line(20, 5, 20, 10)], &shell, &kids), vec![20]);
    // One that takes orphans and is in the session keeps the tie.
    assert!(left_orphaned(&[line(9, 0, 9, 10), line(20, 9, 20, 10)], &shell, &kids).is_empty());
    // 20 ends, the only one with a parent outside the group: 21 is left alone too.
    assert_eq!(left_orphaned(&[shell, line(21, 0, 20, 10)], &t[1], &[child(21, 20, 10)]), vec![20]);
    // Another member that the shell started keeps the tie.
    assert!(left_orphaned(&[shell, line(21, 0, 20, 10), line(22, 10, 20, 10)], &t[1], &[]).is_empty());
    assert!(left_orphaned(&[], &shell, &[]).is_empty());
}

#[test]
fn calls_after_a_stop_do_what_linux_s_do() {
    // read, futex, nanosleep, poll, pause, sigsuspend, wait4: with a limit or without.
    for nr in [3, 240, 162, 168, 29, 179, 114, 280] {
        assert_eq!((after_stop(nr, false), after_stop(nr, true)), (AfterStop::GoesOn, AfterStop::GoesOn), "call {nr}");
    }
    assert_eq!((after_stop(346, false), after_stop(177, true)), (AfterStop::Ends, AfterStop::Ends), "epoll_pwait, sigtimedwait");
    assert_eq!((after_stop(292, false), after_stop(292, true)), (AfterStop::GoesOn, AfterStop::Ends), "recvfrom with SO_RCVTIMEO");
    assert_eq!((after_stop(414, true), after_stop(414, false)), (AfterStop::TimeStood, AfterStop::GoesOn), "ppoll");
}

#[test]
fn apps_signal_only_themselves_and_their_descendants() {
    assert!(may_signal(100, 100, &[]));
    assert!(may_signal(100, 300, &[200, 100]));
    assert!(!may_signal(100, 300, &[200, 1]));
    assert!(!may_signal(300, 100, &[1]), "a child may not signal its parent");
    assert!(!may_signal(100, 101, &[1]), "nor one app another");
}

#[test]
fn shebang_lines() {
    assert_eq!(shebang(b"\x7fELF"), None);
    assert_eq!(shebang(b"#!/bin/python3\nprint(1)"), Some(Ok(("/bin/python3", None))));
    assert_eq!(shebang(b"#! /bin/sh -e -x\n"), Some(Ok(("/bin/sh", Some("-e -x")))));
    assert_eq!(shebang(b"#!/bin/sh"), Some(Ok(("/bin/sh", None))));
    assert_eq!(shebang(b"#!\n"), Some(Err(())));
    let mut long = b"#!/".to_vec();
    long.extend(std::iter::repeat(b'a').take(300));
    assert_eq!(shebang(&long), Some(Err(())));
}

// ---- elf.rs ----

/// A minimal ELF32 ARM file: the header, program headers, then `tail`.
fn elf_file(kind: u16, phdrs: &[[u32; 8]], tail: &[u8]) -> Vec<u8> {
    let mut b = vec![0u8; 52];
    b[..6].copy_from_slice(b"\x7fELF\x01\x01");
    b[16..18].copy_from_slice(&kind.to_le_bytes());
    b[18..20].copy_from_slice(&40u16.to_le_bytes());
    b[24..28].copy_from_slice(&0x1234u32.to_le_bytes());
    b[28..32].copy_from_slice(&52u32.to_le_bytes());
    b[42..44].copy_from_slice(&32u16.to_le_bytes());
    b[44..46].copy_from_slice(&(phdrs.len() as u16).to_le_bytes());
    for h in phdrs {
        for w in h {
            b.extend_from_slice(&w.to_le_bytes());
        }
    }
    b.extend_from_slice(tail);
    b
}
const PT_LOAD: u32 = 1;
const PT_INTERP: u32 = 3;
const PT_PHDR: u32 = 6;

#[test]
fn static_programs_load_as_before() {
    let text = [PT_LOAD, 0, 0x10000, 0, 0x200, 0x200, 5, 0x10000];
    let data = [PT_LOAD, 0x100, 0x30100, 0, 0x40, 0x2000, 6, 0x10000];
    let f = elf_file(2, &[text, data], &[0u8; 0x200]);
    let p = elf::plan(&f).unwrap();
    assert!(!p.pie && !p.interp);
    assert_eq!(p.entry, 0x1234);
    assert_eq!(p.segs.len(), 2);
    assert_eq!(p.span(), (0x10000, 0x33000));
    assert_eq!(p.phdr_at(0), 0x10000 + 52, "headers found in the first segment");
    let pie = elf_file(3, &[[PT_PHDR, 52, 52, 0, 64, 64, 4, 4], text], &[0u8; 0x200]);
    let p = elf::plan(&pie).unwrap();
    assert!(p.pie);
    assert_eq!(p.phdr_at(0x40_0000), 0x40_0000 + 52);
    assert!(!p.loader_ok() || p.pie);
}

#[test]
fn bad_headers_are_refused() {
    let text = [PT_LOAD, 0, 0x10000, 0, 0x200, 0x200, 5, 0x10000];
    let ok = elf_file(2, &[text], &[0u8; 0x200]);
    assert!(elf::plan(&ok).is_ok());
    assert!(elf::plan(&ok[..40]).is_err());
    let mut bad = ok.clone();
    bad[18] = 3; // x86
    assert_eq!(elf::plan(&bad).unwrap_err(), "not an ARM executable");
    let mut bad = ok.clone();
    bad[16] = 1; // ET_REL
    assert_eq!(elf::plan(&bad).unwrap_err(), "not an executable");
    let mut bad = ok.clone();
    bad[44] = 200; // more headers than the file holds
    assert_eq!(elf::plan(&bad).unwrap_err(), "bad program headers");
    let wx = elf_file(2, &[[PT_LOAD, 0, 0x10000, 0, 0x200, 0x200, 7, 0x10000]], &[0u8; 0x200]);
    assert_eq!(elf::plan(&wx).unwrap_err(), "a segment is writable and executable");
    let past = elf_file(2, &[[PT_LOAD, 0x100, 0x10000, 0, 0xffff_ff80, 0xffff_ff80, 5, 0]], &[]);
    assert_eq!(elf::plan(&past).unwrap_err(), "bad segment", "offset + filesz overflows");
    let big = elf_file(2, &[[PT_LOAD, 0, 0x10000, 0, 0x300, 0x200, 5, 0]], &[0u8; 0x400]);
    assert_eq!(elf::plan(&big).unwrap_err(), "bad segment", "filesz > memsz");
    let wrap = elf_file(2, &[[PT_LOAD, 0, 0xffff_f000, 0, 0x10, 0x2000, 6, 0]], &[0u8; 0x10]);
    assert_eq!(elf::plan(&wrap).unwrap_err(), "segment too high");
    let none = elf_file(2, &[[PT_PHDR, 52, 52, 0, 32, 32, 4, 4]], &[]);
    assert_eq!(elf::plan(&none).unwrap_err(), "no loadable segments");
}

#[test]
fn only_musls_loader_may_be_the_interpreter() {
    let text = [PT_LOAD, 0, 0x10000, 0, 0x200, 0x200, 5, 0x10000];
    let at = 52 + 2 * 32;
    let mut path = elf::LOADER.as_bytes().to_vec();
    path.push(0);
    let interp = [PT_INTERP, at, 0, 0, path.len() as u32, path.len() as u32, 4, 1];
    let mut tail = path.clone();
    tail.resize(0x200, 0);
    let dynamic = elf_file(3, &[interp, text], &tail);
    let p = elf::plan(&dynamic).unwrap();
    assert!(p.interp && p.pie);
    assert!(!p.loader_ok(), "a program with an interpreter is not one");
    let refused = |name: &[u8]| {
        let mut t = name.to_vec();
        let n = t.len() as u32;
        t.resize(0x200, 0);
        elf::plan(&elf_file(3, &[[PT_INTERP, at, 0, 0, n, n, 4, 1], text], &t)).is_err()
    };
    assert!(refused(b"/lib/ld-linux-armhf.so.3\0"), "glibc's loader");
    assert!(refused(b"/system/bin/linker\0"), "Android's linker");
    assert!(refused(b"/lib/ld-musl-armhf.so.1"), "not NUL-terminated");
    assert!(refused(b"/lib/ld-musl-armhf.so.1x\0"), "a longer name");
    assert!(refused(b"/tmp/ld-musl-armhf.so.1\0"), "an app-written copy elsewhere");
    assert!(refused(b"lib/ld-musl-armhf.so.1\0"), "a relative path");
    // Pointing outside the file, or twice.
    assert!(elf::plan(&elf_file(3, &[[PT_INTERP, 0xffff_fff0, 0, 0, 24, 24, 4, 1], text], &tail)).is_err());
    assert!(elf::plan(&elf_file(3, &[interp, interp, text], &tail)).is_err());
}

#[test]
fn random_bytes_never_panic() {
    // The loader parses app files inside the runtime: no input may crash it.
    let mut seed = 0x9e37_79b9u32;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed
    };
    let text = [PT_LOAD, 0, 0x10000, 0, 0x200, 0x200, 5, 0x10000];
    let mut tail = elf::LOADER.as_bytes().to_vec();
    tail.push(0);
    tail.resize(0x200, 0);
    let base = elf_file(3, &[[PT_INTERP, 116, 0, 0, 24, 24, 4, 1], text], &tail);
    assert!(elf::plan(&base).is_ok_and(|p| p.interp));
    for _ in 0..20000 {
        let mut f = base.clone();
        for _ in 0..1 + next() % 8 {
            let at = next() as usize % f.len();
            f[at] = next() as u8;
        }
        let len = next() as usize % (f.len() + 1);
        let _ = elf::plan(&f[..len]);
        let _ = elf::plan(&f);
        if let Ok(p) = elf::plan(&f) {
            let _ = (p.span(), p.phdr_at(next().into()));
        }
    }
}

/// A dynamically linked program that names musl's loader.
fn dynamic_program() -> Vec<u8> {
    let text = [PT_LOAD, 0, 0x10000, 0, 0x200, 0x200, 5, 0x10000];
    let mut path = elf::LOADER.as_bytes().to_vec();
    path.push(0);
    let interp = [PT_INTERP, 52 + 2 * 32, 0, 0, path.len() as u32, path.len() as u32, 4, 1];
    path.resize(0x200, 0);
    elf_file(3, &[interp, text], &path)
}

/// musl's libc.so (the loader) as make test-abi builds it: the shipped
/// dry run (elf::check, what execve and the loader use) must take it.
/// make test-abi sets VIOLET_ABI_REQUIRE_LIBC=1 so a missing build fails.
#[test]
fn the_shipped_loader_passes_the_wx_rules() {
    let candidates = ["build/open-toolchain/musl-shared/lib/libc.so", "build/tests/abi/musl-shared/lib/libc.so"];
    let Some(data) = candidates.iter().find_map(|p| std::fs::read(p).ok()) else {
        assert!(std::env::var_os("VIOLET_ABI_REQUIRE_LIBC").is_none(), "musl's libc.so has not been built");
        eprintln!("skipping: musl's libc.so has not been built (make test-abi builds it)");
        return;
    };
    let p = elf::plan(&data).expect("the loader's headers");
    assert!(p.loader_ok());
    for seed in 0..64u8 {
        let layout = vma::Layout::random(&[seed; 24]);
        elf::check(&dynamic_program(), Some(&data), &layout).expect("libc.so as the loader");
    }
}

/// execve's dry run refuses, before the caller is torn down, every image
/// the loader would refuse after: code sharing a 64 KiB page with data
/// (which elf::plan alone lets through), a segment above the program area,
/// a missing or bad loader.
#[test]
fn the_dry_run_finds_what_the_loader_refuses() {
    let layout = vma::Layout::fixed();
    let text = [PT_LOAD, 0, 0x10000, 0, 0x200, 0x200, 5, 0x10000];
    let apart = [PT_LOAD, 0x100, 0x20000, 0, 0x40, 0x2000, 6, 0x10000];
    let ok = elf_file(2, &[text, apart], &[0u8; 0x200]);
    assert_eq!(elf::check(&ok, None, &layout), Ok(()));
    // Data in the same 64 KiB page as the code, not the same 4 KiB page.
    let near = [PT_LOAD, 0x100, 0x18100, 0, 0x40, 0x2000, 6, 0x10000];
    let mixed = elf_file(2, &[text, near], &[0u8; 0x200]);
    assert!(elf::plan(&mixed).is_ok(), "the headers alone are fine");
    assert_eq!(elf::check(&mixed, None, &layout), Err("code shares a 64 KiB page with data"));
    // Data in the code's own 4 KiB page.
    let same = [PT_LOAD, 0x100, 0x10100, 0, 0x40, 0x100, 6, 0x10000];
    assert!(elf::check(&elf_file(2, &[text, same], &[0u8; 0x200]), None, &layout).is_err());
    // Past the program area (the mmap area starts at MMAP_BASE).
    let high = [PT_LOAD, 0, (vma::MMAP_BASE - 0x1000) as u32, 0, 0x200, 0x2000, 5, 0x10000];
    assert_eq!(elf::check(&elf_file(2, &[high], &[0u8; 0x200]), None, &layout), Err("segment too high"));
    // A dynamically linked program needs a loader that keeps the rules too.
    let prog = dynamic_program();
    assert!(elf::check(&prog, None, &layout).is_err());
    let ld_text = [PT_LOAD, 0, 0, 0, 0x200, 0x200, 5, 0x10000];
    let ld_data = [PT_LOAD, 0x100, 0x10000, 0, 0x40, 0x1000, 6, 0x10000];
    let ld = elf_file(3, &[ld_text, ld_data], &[0u8; 0x200]);
    assert_eq!(elf::check(&prog, Some(&ld), &layout), Ok(()));
    let ld_mixed = elf_file(3, &[ld_text, [PT_LOAD, 0x100, 0x8000, 0, 0x40, 0x1000, 6, 0x10000]], &[0u8; 0x200]);
    assert!(elf::check(&prog, Some(&ld_mixed), &layout).is_err());
    assert!(elf::check(&prog, Some(&prog), &layout).is_err(), "a loader with an interpreter");
}

/// A timer of a few microseconds must not keep the runtime awake: periods
/// and first expiries are at least TIMER_MIN, a timer that somehow has a
/// shorter one still moves on by TIMER_MIN, and the run loop is never asked
/// to look again sooner than TIMER_MIN from now.
#[test]
fn an_itimerval_has_longs_of_the_app() {
    for word in [4, 8] {
        let b = put_itimerval(2_500_000_000, 1_000_001_999, word);
        assert_eq!(b[..word], 2u64.to_le_bytes()[..word]);
        assert_eq!(b[3 * word..4 * word], 1u64.to_le_bytes()[..word]);
        assert_eq!(itimerval(&b, word), Some((2_500_000_000, 1_000_001_000)), "whole microseconds");
        assert_eq!(itimerval(&b[..4 * word - 1], word), None);
        // Linux: EINVAL for a second of microseconds and for a negative time.
        for (field, v) in [(1, 1_000_000i64), (3, 1_000_000), (0, -1), (2, -1), (3, -1)] {
            let mut b = [0u8; 32];
            b[field * word..(field + 1) * word].copy_from_slice(&v.to_le_bytes()[..word]);
            assert_eq!(itimerval(&b, word), None, "{field} {v}");
        }
    }
    let mut far = [0u8; 32];
    far[16..24].copy_from_slice(&i64::MAX.to_le_bytes());
    assert_eq!(itimerval(&far, 8), Some((0, u64::MAX)));
}

#[test]
fn timers_have_a_floor() {
    assert_eq!(timer_ns(0), 0);
    assert_eq!(timer_ns(1), TIMER_MIN);
    assert_eq!(timer_ns(1000), TIMER_MIN);
    assert_eq!(timer_ns(5 * TIMER_MIN), 5 * TIMER_MIN);
    // A 1 us periodic timer (as setitimer(1us, 1us) asked before the clamp).
    let mut t = Timer { id: ITIMER, at: 100, every: 1000, sig: SIGALRM, ..Default::default() };
    let mut now = 100;
    let mut fired = 0;
    for _ in 0..1000 {
        if t.expire(now) {
            fired += 1;
        }
        assert!(t.at >= now + TIMER_MIN || t.at > now, "re-armed in the past");
        now += 1000; // the loop spinning every microsecond
    }
    // 1 ms of spinning: at most a couple of expiries, not a thousand.
    assert!(fired <= 2, "fired {fired} times in 1 ms");
    // Overdue timers do not make the loop spin either.
    let late = Timer { id: 0, at: 5, every: 0, ..Default::default() };
    assert_eq!(soonest(&[late], 1_000_000_000), Some(1_000_000_000 + TIMER_MIN));
}

/// A SIGSEGV handler that returns to the same fault: rt_sigreturn (which
/// ends every handler) must not reset the fault count, other calls do.
#[test]
fn sigreturn_does_not_reset_the_fault_count() {
    assert!(!fault_reset(173));
    assert!(fault_reset(4));
    assert!(fault_reset(162));
    let mut t: Thread<()> = Thread::new(0);
    let mut rounds = 0;
    // fault -> handler -> rt_sigreturn -> the same fault, as syscall() and fault_signal count them.
    while t.faults <= FAULT_LIMIT {
        t.faults += 1; // fault_signal
        if fault_reset(173) {
            t.faults = 0; // syscall() at the gate's rt_sigreturn
        }
        rounds += 1;
        assert!(rounds < 10 * FAULT_LIMIT, "the re-fault loop never ends");
    }
    assert_eq!(rounds, FAULT_LIMIT + 1);
}

#[test]
fn alignment_faults_are_told_apart() {
    // Short descriptors: FS[4] is bit 10, FS[3:0] bits 3:0; WnR (bit 11) does not matter.
    assert!(alignment_fault(0x001));
    assert!(alignment_fault(0x801));
    assert!(!alignment_fault(0x005)); // translation fault, section
    assert!(!alignment_fault(0x007)); // translation fault, page
    assert!(!alignment_fault(0x00f)); // permission fault
    assert!(!alignment_fault(0x401)); // FS 0b10001: not alignment
    // LPAE (bit 9): status 0b100001 is alignment.
    assert!(alignment_fault(0x221));
    assert!(!alignment_fault(0x207));
}

#[test]
fn zombies_and_children_are_capped() {
    let mut kids = Vec::new();
    while room_for_child(&kids) {
        kids.push(Child { pid: 100 + kids.len() as u32, status: Some(0), exit_signal: SIGCHLD, group: 100, session: 100, change: None, ran: [0; 2] });
        assert!(kids.len() <= 1000, "children are never capped");
    }
    assert_eq!(kids.len(), MAX_CHILDREN);
    // Reaping one makes room again.
    let (k, _) = wait_pick(&kids, -1, 1, WEXITED).unwrap().unwrap();
    kids.remove(k);
    assert!(room_for_child(&kids));
}

/// Violet Shield sees the program that runs, never argv[0].
#[test]
fn shield_sees_the_real_program() {
    let s = |v: &[&str]| v.iter().map(|a| a.to_string()).collect::<Vec<_>>();
    assert_eq!(exec_line("/tmp/payload", &s(&["/apps/home"])), "/tmp/payload");
    assert_eq!(exec_line("/tmp/payload", &s(&["/apps/home", "-x"])), "/tmp/payload -x");
    // A script: execve has put the interpreter first and the script after it.
    assert_eq!(exec_line("/bin/python3", &s(&["/bin/python3", "/tmp/s.py", "a"])), "/bin/python3 /tmp/s.py a");
}

/// The fork helper: the gate calls it like a handler (blx r3), it makes the
/// private FORK_NR call and returns into the gate.
#[test]
fn the_fork_helper_follows_the_gate() {
    let k = ((FORK_HELPER - GATE_OFFSET) / 4) as usize;
    assert_eq!(GATE[k - 1], 0xe7f000f0, "the helper follows the gate's last word");
    let mov = GATE[k];
    assert_eq!(mov & 0xffff_f000, 0xe3a0_7000, "mov r7, #imm");
    let (rot, imm) = ((mov >> 8) & 0xf, mov & 0xff);
    assert_eq!(imm.rotate_right(2 * rot), FORK_NR);
    assert_eq!(GATE[k + 1], 0xef000000); // svc #0
    assert_eq!(GATE[k + 2], 0xe12fff1e); // bx lr
    assert!(GATE_OFFSET as usize + GATE.len() * 4 <= 0x10000, "the gate fits in the trampoline page");
}

// ---- elf.rs: AArch64 (ELF64) programs ----

/// A minimal ELF64 AArch64 file. Each header: (type, flags, offset, vaddr, filesz, memsz).
fn elf64_file(kind: u16, phdrs: &[(u32, u32, u64, u64, u64, u64)], tail: &[u8]) -> Vec<u8> {
    let mut b = vec![0u8; 64];
    b[..6].copy_from_slice(b"\x7fELF\x02\x01");
    b[16..18].copy_from_slice(&kind.to_le_bytes());
    b[18..20].copy_from_slice(&183u16.to_le_bytes());
    b[24..32].copy_from_slice(&0x40_1234u64.to_le_bytes());
    b[32..40].copy_from_slice(&64u64.to_le_bytes());
    b[54..56].copy_from_slice(&56u16.to_le_bytes());
    b[56..58].copy_from_slice(&(phdrs.len() as u16).to_le_bytes());
    for &(t, f, off, va, fs, ms) in phdrs {
        b.extend_from_slice(&t.to_le_bytes());
        b.extend_from_slice(&f.to_le_bytes());
        for v in [off, va, va, fs, ms, 0x1000] {
            b.extend_from_slice(&v.to_le_bytes());
        }
    }
    b.extend_from_slice(tail);
    b
}
const TOP64: u64 = 0x8000_0000_0000;

#[test]
fn aarch64_programs_plan_like_aarch32_ones() {
    let text = (PT_LOAD, 5, 0, 0x40_0000, 0x200, 0x200);
    let data = (PT_LOAD, 6, 0x200, 0x41_0200, 0x40, 0x2000);
    let f = elf64_file(2, &[text, data], &[0u8; 0x300]);
    let p = elf::plan64(&f, TOP64).unwrap();
    assert!(!p.pie && !p.interp && !p.mixed_pages());
    assert_eq!((p.entry, p.segs.len()), (0x40_1234, 2));
    assert_eq!(p.span(), (0x40_0000, 0x41_3000));
    assert_eq!(p.phdr_at(0), 0x40_0000 + 64);
    // A dynamically linked PIE naming musl's AArch64 loader, with segments
    // that need 64-bit addresses once placed.
    let ld = b"/lib/ld-musl-aarch64.so.1\0";
    let at = 64 + 3 * 56;
    let pie = elf64_file(3, &[(PT_PHDR, 4, 64, 64, 3 * 56, 3 * 56), (PT_INTERP, 4, at as u64, at as u64, ld.len() as u64, ld.len() as u64), (PT_LOAD, 5, 0, 0, 0x400, 0x400)],
                         &[ld.as_slice(), &[0u8; 0x400]].concat());
    let p = elf::plan64(&pie, TOP64).unwrap();
    assert!(p.pie && p.interp && !p.loader_ok());
    assert_eq!(p.phdr_at(0x5555_0000_0000), 0x5555_0000_0040);
    // The loader itself: a PIE with no interpreter.
    let loader = elf64_file(3, &[(PT_LOAD, 5, 0, 0, 0x100, 0x100)], &[0u8; 0x100]);
    assert!(elf::plan64(&loader, TOP64).unwrap().loader_ok());
}

#[test]
fn aarch64_programs_are_refused_as_aarch32_ones_are() {
    let text = (PT_LOAD, 5, 0, 0x40_0000, 0x200, 0x200);
    let ok = elf64_file(2, &[text], &[0u8; 0x200]);
    assert!(elf::plan64(&ok, TOP64).is_ok());
    assert!(elf::plan64(&ok[..60], TOP64).is_err());
    // Each ABI's loader takes only its own programs.
    assert_eq!(elf::plan(&ok).unwrap_err(), "not a 32-bit little-endian ELF file");
    let arm32 = elf_file(2, &[[PT_LOAD, 0, 0x10000, 0, 0x200, 0x200, 5, 0x10000]], &[0u8; 0x200]);
    assert_eq!(elf::plan64(&arm32, TOP64).unwrap_err(), "not a 64-bit little-endian ELF file");
    let mut bad = ok.clone();
    bad[18] = 62; // x86-64
    assert_eq!(elf::plan64(&bad, TOP64).unwrap_err(), "not an AArch64 executable");
    let mut bad = ok.clone();
    bad[16] = 1;
    assert_eq!(elf::plan64(&bad, TOP64).unwrap_err(), "not an executable");
    let mut bad = ok.clone();
    bad[56] = 200;
    assert_eq!(elf::plan64(&bad, TOP64).unwrap_err(), "bad program headers");
    let mut bad = ok.clone();
    bad[32..40].copy_from_slice(&u64::MAX.to_le_bytes());
    assert_eq!(elf::plan64(&bad, TOP64).unwrap_err(), "bad program headers", "phoff overflows");
    // W^X, sizes and placement.
    let wx = elf64_file(2, &[(PT_LOAD, 7, 0, 0x40_0000, 0x200, 0x200)], &[0u8; 0x200]);
    assert_eq!(elf::plan64(&wx, TOP64).unwrap_err(), "a segment is writable and executable");
    let past = elf64_file(2, &[(PT_LOAD, 5, 0x100, 0x40_0000, u64::MAX - 0x80, u64::MAX - 0x80)], &[]);
    assert_eq!(elf::plan64(&past, TOP64).unwrap_err(), "bad segment");
    let big = elf64_file(2, &[(PT_LOAD, 5, 0, 0x40_0000, 0x300, 0x200)], &[0u8; 0x400]);
    assert_eq!(elf::plan64(&big, TOP64).unwrap_err(), "bad segment", "filesz > memsz");
    let high = elf64_file(2, &[(PT_LOAD, 6, 0, TOP64 - 0x1000, 0x10, 0x2000)], &[0u8; 0x10]);
    assert_eq!(elf::plan64(&high, TOP64).unwrap_err(), "segment too high", "past user space");
    let wrap = elf64_file(2, &[(PT_LOAD, 6, 0, u64::MAX - 0xfff, 0x10, 0x2000)], &[0u8; 0x10]);
    assert_eq!(elf::plan64(&wrap, TOP64).unwrap_err(), "segment too high");
    // Code and data on one 4 KiB page.
    let mixed = elf64_file(2, &[(PT_LOAD, 5, 0, 0x40_0000, 0x200, 0x200), (PT_LOAD, 6, 0x200, 0x40_0200, 0x10, 0x10)], &[0u8; 0x210]);
    assert!(elf::plan64(&mixed, TOP64).unwrap().mixed_pages());
    // Only musl's AArch64 loader, exactly: not the AArch32 one, not a prefix.
    for name in [&b"/lib/ld-musl-armhf.so.1\0"[..], b"/lib/ld-musl-aarch64.so.1", b"/lib/ld-musl-aarch64.so.1x\0", b"/tmp/ld.so\0"] {
        let at = 64 + 2 * 56;
        let f = elf64_file(2, &[(PT_INTERP, 4, at as u64, 0, name.len() as u64, name.len() as u64), text], &[name, &[0u8; 0x200]].concat());
        assert!(elf::plan64(&f, TOP64).unwrap_err().contains("unsupported loader"), "{:?}", std::str::from_utf8(name));
    }
    let none = elf64_file(2, &[(PT_PHDR, 4, 64, 64, 56, 56)], &[]);
    assert_eq!(elf::plan64(&none, TOP64).unwrap_err(), "no loadable segments");
}

#[test]
fn aarch64_programs_keep_their_whole_addresses() {
    // The 64-bit runtime places apps by vma::Layout64, above 4 GiB: an
    // AArch64 program's plan keeps its 64-bit addresses and sizes whole.
    let text = (PT_LOAD, 5, 0, 0x40_0000, 0x200, 0x200);
    let data = (PT_LOAD, 6, 0x200, 0x41_0200, 0x40, 0x2000);
    let f = elf64_file(2, &[text, data], &[0u8; 0x300]);
    let p = elf::plan64(&f, TOP64).unwrap();
    assert!(!p.pie && !p.interp);
    assert_eq!((p.entry, p.phentsize, p.segs.len()), (0x40_1234, 56, 2));
    assert_eq!(p.segs[1], elf::Seg { vaddr: 0x41_0200, offset: 0x200, filesz: 0x40, memsz: 0x2000, flags: 6 });
    assert_eq!(p.span(), (0x40_0000, 0x41_3000));
    // Above 4 GiB: kept as it is, never cut to its low word.
    let high = elf64_file(2, &[(PT_LOAD, 5, 0, 0x1_0000_0000, 0x200, 0x200)], &[0u8; 0x200]);
    assert_eq!(elf::plan64(&high, TOP64).unwrap().segs[0].vaddr, 0x1_0000_0000);
    let huge = elf64_file(3, &[(PT_LOAD, 6, 0, 0, 0x100, 0x1_0000_0000)], &[0u8; 0x100]);
    assert_eq!(elf::plan64(&huge, TOP64).unwrap().segs[0].memsz, 0x1_0000_0000);
    // A PIE at a Layout64 base: its regions are 47-bit addresses in the
    // program band, the W^X rules the same; past the band it is refused.
    let pie = elf64_file(3, &[(PT_LOAD, 5, 0, 0, 0x200, 0x200), (PT_LOAD, 6, 0x200, 0x1_0200, 0x40, 0x2000)], &[0u8; 0x300]);
    let plan = elf::plan64(&pie, TOP64).unwrap();
    for seed in [[0u8; 24], [0x55; 24], [0xff; 24]] {
        let l: vma::Layout = vma::Layout64::random(&seed).into();
        let mut vmas = Vec::new();
        for s in &plan.segs {
            elf::region(&mut vmas, s, l.pie_base, l.mmap_base).unwrap();
        }
        assert_eq!(vmas[0], vma::Vma { start: l.pie_base, end: l.pie_base + 0x1000, prot: vma::PROT_READ | vma::PROT_EXEC });
        assert!(vmas.iter().all(|v| v.start >= 1 << 32 && v.end <= l.mmap_base) && !vma::mixed(&vmas));
        assert_eq!(elf::region(&mut vmas, &plan.segs[1], l.mmap_base - 0x1000, l.mmap_base), Err("segment too high"));
    }
    // The AArch32 runtime (and the host) loads ELF32 only.
    assert!(!vma::WIDE);
    assert_eq!(elf::plan(&f).unwrap_err(), "not a 32-bit little-endian ELF file");
    assert_eq!(elf::LOADER, "/lib/ld-musl-armhf.so.1");
}

/// Shell 10 with a supervisor 20 (a session of its own, takes orphans) whose
/// command 30 started 40; job 50 leads its own group; 90 is another app.
fn table() -> Vec<Process> {
    let p = |pid, ppid, group, session, reaper| Process { pid, ppid, kin: Kin { group, session, reaper, apart: false, born: 1_230_000_000, umask: signal::Umask(0o027) } };
    vec![p(10, 0, 10, 10, false), p(20, 10, 20, 20, true), p(30, 20, 20, 20, false), p(40, 30, 20, 20, false), p(50, 10, 50, 10, false), p(60, 10, 10, 10, false), p(90, 0, 90, 90, false)]
}

#[test]
fn a_signal_to_a_group_reaches_its_members_the_sender_may_signal() {
    let t = table();
    let sent = |sender, pid, sig| group_targets(&t, sender, pid, sig).map(|k| k.into_iter().map(|k| t[k].pid).collect::<Vec<_>>());
    let pids = |sender, pid| sent(sender, pid, 15);
    assert_eq!(pids(10, 0), Ok(vec![10, 60]), "0: the caller's group, not a job's or another session's");
    assert_eq!(pids(10, -20), Ok(vec![20, 30, 40]));
    assert_eq!(pids(10, -50), Ok(vec![50]));
    assert_eq!(pids(10, -1), Ok(vec![20, 30, 40, 50, 60]), "-1: everything below it, not itself");
    assert_eq!(pids(60, 0), Ok(vec![60]), "its parent is in its group, but not its to signal");
    assert_eq!(pids(30, -20), Ok(vec![30, 40]));
    assert_eq!(pids(10, -90), Err(-1), "another app's group: EPERM");
    assert_eq!(pids(10, -77), Err(-3), "nobody's group: ESRCH");
    assert_eq!(pids(50, -1), Err(-3));
    // A stop signal (SIGSTOP, SIGTSTP, SIGTTIN, SIGTTOU) to its own group reaches who started it too, by 0 and by the group's number.
    for sig in SIGSTOP..=22 {
        assert_eq!((sent(60, 0, sig), sent(60, -10, sig), sent(30, 0, sig)), (Ok(vec![10, 60]), Ok(vec![10, 60]), Ok(vec![20, 30, 40])));
        assert_eq!(sent(60, -20, sig), Err(-1), "another group of its tree");
        assert_eq!(sent(60, -90, sig), Err(-1), "another app's");
        assert_eq!(sent(30, -1, sig), Ok(vec![40]), "-1 is as for any signal");
    }
    for sig in [0, 1, SIGKILL, SIGCONT] {
        assert_eq!(sent(60, 0, sig), Ok(vec![60]), "only what stops");
    }
}

#[test]
fn a_process_moves_itself_and_its_children_between_groups_of_its_session() {
    let t = table();
    assert_eq!(regroup(&t, 60, 0, 0), Ok((60, 60)), "it leads a group of its own");
    assert_eq!(regroup(&t, 10, 60, 50), Ok((60, 50)), "a child joins a job");
    assert_eq!(regroup(&t, 10, 0, 0), Ok((10, 10)), "where it is already");
    assert_eq!(regroup(&t, 10, 60, 77), Err(-1), "no such group");
    assert_eq!(regroup(&t, 10, 60, 20), Err(-1), "a group of another session");
    assert_eq!(regroup(&t, 10, 20, 10), Err(-1), "the leader of another session");
    assert_eq!(regroup(&t, 60, 50, 50), Err(-3), "not its child");
    assert_eq!(regroup(&t, 10, 30, 30), Err(-3), "a grandchild");
    assert_eq!(regroup(&t, 10, 60, u32::MAX), Err(-22));
}

#[test]
fn an_ended_child_keeps_its_group_until_it_is_waited_for() {
    // `true | sleep 1` under job control: 41 leads the job and may end before 60 joins it.
    let child = |pid, status, session| Child { pid, status, exit_signal: SIGCHLD, group: pid, session, change: None, ran: [0; 2] };
    let mut t = table();
    assert_eq!(regroup(&t, 10, 60, 41), Err(-1));
    t.extend(ended(10, &[child(41, Some(exited(0)), 10), child(42, Some(exited(0)), 42), child(50, None, 10)]));
    assert_eq!(regroup(&t, 10, 60, 41), Ok((60, 41)), "the shell puts it there");
    assert_eq!(regroup(&t, 60, 0, 41), Ok((60, 41)), "or it goes there itself");
    assert_eq!(regroup(&t, 10, 41, 41), Ok((41, 41)), "the shell and 41 both make the group");
    assert_eq!(regroup(&t, 60, 41, 41), Err(-3), "not its child");
    assert_eq!(regroup(&t, 10, 60, 42), Err(-1), "42 had a session of its own");
    assert_eq!(t.iter().filter(|p| p.pid == 50).count(), 1, "one that runs has a line already");
}

#[test]
fn orphans_go_to_the_nearest_ancestor_that_takes_them() {
    let t = table();
    assert_eq!(adopter(&t, 20), 20, "30 ends: 40 goes to its supervisor");
    assert_eq!(adopter(&t, 30), 20);
    assert_eq!(adopter(&t, 10), 0, "20 ends: nobody above it takes them");
    assert_eq!(adopter(&t, 0), 0);
}

#[test]
fn an_orphan_that_went_with_its_parent_can_be_waited_for() {
    let child = |status| Child { pid: 41, status, exit_signal: SIGCHLD, group: 20, session: 20, change: None, ran: [0; 2] };
    assert_eq!(orphan_status(&child(None), true), None, "it runs on");
    assert_eq!(orphan_status(&child(Some(exited(3))), false), Some(exited(3)), "a zombie, as it ended");
    // The parent was killed between vfork and its child's execve.
    let status = orphan_status(&child(None), false);
    assert_eq!(status, Some(signaled(SIGKILL, false)));
    assert_eq!(wait_pick(&[child(status)], -1, 10, WEXITED), Ok(Some((0, signaled(SIGKILL, false)))), "wait4(-1) does not wait for ever");
}

const MS: u64 = 1_000_000;

#[test]
fn a_childs_processor_time_is_its_parents_once_it_was_waited_for() {
    let child = |pid, exit_signal| Child { pid, status: None, exit_signal, group: 10, session: 10, change: None, ran: [0; 2] };
    let mut p = Proc::<()>::new(1);
    p.children = vec![child(41, SIGCHLD), child(42, SIGCHLD), child(43, 0)];
    p.children[1].change = Some(stopped(19));
    assert_eq!(p.waited(1, WUNTRACED | WNOWAIT).change, Some(stopped(19)));
    assert_eq!(p.waited(1, WUNTRACED).change, Some(stopped(19)), "a look before left the news");
    assert_eq!((p.children.len(), p.children[1].change), (3, None), "it runs on");
    assert_eq!(p.child_ended(0, exited(0), [300 * MS, 40 * MS]), SIGCHLD);
    assert_eq!(p.children_ran, [0; 2], "not yet");
    assert_eq!(p.waited(0, WEXITED | WNOWAIT).ran, [300 * MS, 40 * MS]);
    assert_eq!((p.children.len(), p.children_ran), (3, [0; 2]), "a look takes nothing");
    assert_eq!(p.waited(0, WEXITED).ran, [300 * MS, 40 * MS]);
    assert_eq!((p.children.len(), p.children_ran), (2, [300 * MS, 40 * MS]));
    // Nobody waits for a child when SIGCHLD is ignored, and its time is nobody's.
    p.actions[SIGCHLD as usize - 1].handler = SIG_IGN;
    assert_eq!(p.child_ended(0, exited(0), [500 * MS, 0]), SIGCHLD);
    assert_eq!((p.children.len(), p.children_ran), (1, [300 * MS, 40 * MS]));
    assert_eq!(p.child_ended(0, exited(0), [MS, 0]), 0, "it was to end without a signal");
    assert_eq!(p.children.len(), 1, "so it is waited for all the same");
}

// ---- procfs.rs ----

#[test]
fn a_proc_path_names_a_process_and_one_of_its_threads() {
    use procfs::split;
    assert_eq!(split("/proc/self"), Some((None, None, "")));
    assert_eq!(split("/proc/42"), Some((Some(42), None, "")));
    assert_eq!(split("/proc/self/exe"), Some((None, None, "exe")));
    assert_eq!(split("/proc/42/task"), Some((Some(42), None, "task")));
    assert_eq!(split("/proc/42/task/43"), Some((Some(42), Some(43), "")));
    assert_eq!(split("/proc/42/task/43/stat"), Some((Some(42), Some(43), "stat")));
    assert_eq!(split("/proc/self/exe/x"), Some((None, None, "exe/x")), "no such file: files() has none with a /");
    for path in ["/proc", "/proc/", "/proc/exe", "/proc/stat", "/proc/-1", "/proc/42/task/x", "/tmp/self/exe", "/processes/42"] {
        assert_eq!(split(path), None, "{path}");
    }
}

#[test]
fn of_a_process_of_another_tree_only_what_a_list_needs_is_there() {
    let names = |own, thread| procfs::files(own, thread).iter().map(|f| f.0).collect::<Vec<_>>();
    assert_eq!(names(false, false), ["cmdline", "comm", "stat", "statm", "status", "task"], "no exe, cwd, descriptors or children");
    assert_eq!(names(false, true), ["comm", "stat", "status"]);
    assert!(names(false, false).iter().all(|n| names(true, false).contains(n)));
    assert!(names(false, true).iter().all(|n| names(true, true).contains(n)));
}

fn task(process: &Process) -> procfs::Task<'_> {
    let second = 1000 * MS;
    procfs::Task {
        process, id: process.pid, name: "a (long) program name", state: 'S', threads: 3, tty: (0x8800, 20),
        ran: [2 * second, 3 * second + 9 * MS], children: [4 * second, 5 * second], space: 40960, held: 8192, core: 5,
    }
}

#[test]
fn a_stat_line_has_the_fields_where_linux_has_them() {
    let table = table();
    let line = task(&table[2]).stat();
    let (head, rest) = line.trim_end().rsplit_once(')').unwrap();
    assert_eq!(head, "30 (a (long) progra");
    let fields: Vec<&str> = rest.split_whitespace().collect();
    // proc(5) counts from 1: state is field 3.
    let field = |n: usize| fields[n - 3];
    assert_eq!((field(3), field(4), field(5), field(6)), ("S", "20", "20", "20"));
    assert_eq!((field(7), field(8)), ("34816", "20"), "the terminal and the group in front");
    assert_eq!((field(14), field(15), field(16), field(17)), ("200", "300", "400", "500"), "user, system, children's");
    assert_eq!((field(18), field(19), field(20), field(22)), ("20", "0", "3", "123"), "priority, nice, threads, start");
    assert_eq!((field(23), field(24)), ("40960", "2"), "bytes, and pages of 4 KiB");
    assert_eq!((field(38), field(39)), ("17", "5"), "SIGCHLD, and the core");
    assert_eq!(fields.len(), 50, "52 fields");
}

#[test]
fn status_and_statm_say_the_same_as_stat() {
    let table = table();
    let t = procfs::Task { id: 31, ..task(&table[2]) };
    let status = t.status(3, 4);
    let line = |key: &str| status.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix(':')).map(str::trim);
    assert_eq!((line("Name"), line("Tgid"), line("Pid"), line("PPid")), (Some("a (long) progra"), Some("30"), Some("31"), Some("20")));
    assert_eq!((line("State"), line("Threads"), line("TracerPid")), (Some("S (sleeping)"), Some("3"), Some("0")));
    assert_eq!((line("VmSize"), line("VmRSS")), (Some("40 kB"), Some("8 kB")));
    assert_eq!((line("FDSize"), line("Cpus_allowed_list"), line("Uid")), (Some("64"), Some("0-3"), Some("0\t0\t0\t0")), "getuid's answer");
    assert_eq!(t.statm(), "10 2 0 0 0 0 0\n");
}

#[test]
fn threads_that_want_to_run_share_their_core() {
    let mut cores = procfs::Cores::default();
    let (mut a, mut b, mut c) = (Time { core: 1, ..Time::default() }, Time { core: 1, ..Time::default() }, Time { core: 2, ..Time::default() });
    cores.start(&mut a, 0);
    cores.start(&mut c, 0);
    cores.start(&mut b, 10 * MS); // a had 10 ms alone
    cores.stop(&mut a, 30 * MS); // and 10 of the 20 with b
    assert_eq!((a.ran, a.since), ([20 * MS, 0], None));
    cores.stop(&mut b, 35 * MS);
    assert_eq!(b.ran[0], 15 * MS, "10 with a, 5 alone");
    cores.stop(&mut b, 40 * MS);
    assert_eq!(b.ran[0], 15 * MS, "it was not running");
    assert_eq!(cores.times(1, 50 * MS), [35 * MS, 0, 15 * MS]);
    assert_eq!(cores.times(3, 50 * MS), [0, 0, 50 * MS]);
    // While nothing calls, the book is brought up to date for who reads it.
    cores.close(50 * MS);
    cores.anew(&mut c, 2, true);
    assert_eq!((c.ran[0], cores.times(2, 50 * MS)), (50 * MS, [50 * MS, 0, 0]));
    // It moves to another core, and what it had comes along.
    cores.close(60 * MS);
    cores.anew(&mut c, 1, true);
    cores.stop(&mut c, 65 * MS);
    assert_eq!(c.ran[0], 65 * MS);
    assert_eq!((cores.times(1, 65 * MS)[0], cores.times(2, 65 * MS)[0]), (40 * MS, 60 * MS));
}

#[test]
fn on_the_runtimes_own_core_a_program_runs_while_the_runtime_sleeps() {
    let mut cores = procfs::Cores::default();
    let mut t = Time::default();
    cores.start(&mut t, 0);
    cores.slept = 30 * MS;
    cores.stop(&mut t, 100 * MS);
    assert_eq!(t.ran[0], 30 * MS);
    assert_eq!(cores.times(0, 100 * MS), [30 * MS, 70 * MS, 0]);
    cores.slept = 80 * MS;
    cores.close(150 * MS);
    assert_eq!(cores.times(0, 150 * MS), [30 * MS, 70 * MS, 50 * MS], "asleep, and nobody wanted to run");
}

#[test]
fn a_thread_that_ends_in_its_call_leaves_no_trace_in_the_book() {
    let mut cores = procfs::Cores::default();
    let mut gone = Time { core: 1, ..Time::default() };
    cores.start(&mut gone, 0);
    // Killed while it ran: the runtime closes the book and puts the living back.
    let mut left = Time { core: 1, ..Time::default() };
    cores.close(10 * MS);
    cores.anew(&mut left, 1, true);
    cores.stop(&mut left, 30 * MS);
    assert_eq!(left.ran[0], 20 * MS, "it had the core alone");
}

#[test]
fn the_load_follows_linux() {
    let mut load = 0;
    let after = |load: &mut u32, times: usize, running: u32| {
        for _ in 0..times {
            *load = procfs::next_load(*load, 1884, running * 2048);
        }
        f64::from(*load) / 2048.0
    };
    // One busy thread for a minute: 1 - 1/e; for ten: 1. Then a minute of nothing.
    assert!((after(&mut load, 12, 1) - 0.632).abs() < 0.01);
    assert_eq!(after(&mut load, 120, 1), 1.0);
    assert!((after(&mut load, 12, 0) - 0.368).abs() < 0.01);
    assert_eq!(after(&mut load, 200, 0), 0.0);
    let mut cores = procfs::Cores::default();
    cores.start(&mut Time { core: 1, ..Time::default() }, 0);
    for now in 0..=60 {
        cores.count_load(now * 1000 * MS);
    }
    assert!((f64::from(cores.load[0]) / 2048.0 - 0.632).abs() < 0.01, "every 5 s, however often it is asked");
    let (mut slept, now) = (procfs::Cores::default(), 60_000 * MS);
    slept.load = cores.load;
    slept.count_load(now);
    assert!((f64::from(slept.load[0]) / 2048.0 - 0.632 * 0.368).abs() < 0.01, "a minute in which nobody asked");
}

#[test]
fn the_load_of_an_idle_phone_is_low_although_a_call_wakes_it() {
    // Every 100 ms a thread runs for 9 ms and calls, which takes 1 ms, and
    // the loop looks at the load just after it answered.
    let (mut cores, mut t) = (procfs::Cores::default(), Time { core: 1, ..Time::default() });
    for n in 0..6000 {
        let now = n * 100 * MS;
        cores.serve(&mut t, MS);
        cores.start(&mut t, now);
        cores.count_load(now);
        cores.stop(&mut t, now + 9 * MS);
    }
    assert!((f64::from(cores.load[0]) / 2048.0 - 0.1).abs() < 0.01, "{}", f64::from(cores.load[0]) / 2048.0);
    assert_eq!(t.ran, [6000 * 9 * MS, 6000 * MS]);
}

#[test]
fn the_texts_of_the_system_are_as_linux_writes_them() {
    let s = 1000 * MS;
    let cores = [[s, 2 * s, 7 * s], [3 * s, 0, 7 * s]];
    let stat = procfs::stat(&cores, 1_700_000_000, 9, 2);
    let lines: Vec<&str> = stat.lines().collect();
    assert_eq!(&lines[..3], ["cpu  400 0 200 1400 0 0 0 0 0 0", "cpu0 100 0 200 700 0 0 0 0 0 0", "cpu1 300 0 0 700 0 0 0 0 0 0"]);
    assert_eq!(&lines[3..], ["intr 0", "ctxt 0", "btime 1700000000", "processes 9", "procs_running 2", "procs_blocked 0"]);
    assert_eq!(procfs::uptime(10 * s + 50 * MS, &cores), "10.05 14.00\n");
    assert_eq!(procfs::loadavg([2048, 1024, 0], 1, 30, 117), "1.00 0.50 0.00 1/30 117\n");
    let memory = procfs::meminfo(1_048_576, 500_000, 3000, 1000);
    assert!(memory.starts_with("MemTotal:        1048576 kB\nMemFree:          500000 kB\nMemAvailable:     501000 kB\n"), "{memory}");
    assert!(memory.contains("\nCached:             3000 kB\n") && memory.contains("\nSwapTotal:             0 kB\n"), "{memory}");
}

#[test]
fn a_command_line_is_cut_at_4_kib() {
    let line = |args: &[&str]| procfs::cmdline(&args.iter().map(|a| String::from(*a)).collect::<Vec<_>>());
    assert_eq!(line(&["ls", "", "-l a"]), "ls\0\0-l a\0");
    assert_eq!(line(&[]), "");
    let long = line(&["cat", &"\u{e9}".repeat(3000), "more"]);
    assert!(long.len() <= 4096 && long.len() > 4090 && long.starts_with("cat\0\u{e9}"));
}

#[test]
fn sys_has_the_cores_and_nothing_else() {
    use procfs::sys;
    let dir = |path: &str| sys(path, 4).unwrap().unwrap().into_iter().map(|e| e.0).collect::<Vec<_>>();
    assert_eq!(dir("/sys"), ["devices"]);
    assert_eq!(dir("/sys/devices/system"), ["cpu"]);
    assert_eq!(dir("/sys/devices/system/cpu"), ["cpu0", "cpu1", "cpu2", "cpu3", "online", "possible", "present"]);
    assert!(dir("/sys/devices/system/cpu/cpu3").is_empty());
    assert_eq!(sys("/sys/devices/system/cpu/online", 4), Some(Err("0-3\n".into())));
    assert_eq!(sys("/sys/devices/system/cpu/online", 1), Some(Err("0\n".into())));
    for path in ["/system", "/sys/block", "/sys/devices/system/cpu/cpu4", "/sys/devices/system/cpu/cpu03", "/sys/devices/system/cpu/"] {
        assert_eq!(sys(path, 4), None, "{path}");
    }
}

#[test]
fn select_asks_poll_and_puts_the_answer_in_its_sets() {
    use select::*;
    // Whole longs of the program.
    assert_eq!([0, 1, 32, 33, 64, 65].map(|n| bytes(n, false)), [0, 4, 4, 8, 8, 12]);
    assert_eq!([0, 1, 64, 65].map(|n| bytes(n, true)), [0, 8, 8, 16]);
    // Descriptors 0 and 9 for reading, 9 for writing, 3 for exceptions; 12 is not below n; the sets may be missing.
    let given = [vec![1, 0x12, 0, 0], vec![0, 2, 0, 0], vec![8, 0, 0, 0]];
    let fds = asked(&given, 12);
    assert_eq!(fds, [(0, 1), (3, 2), (9, 1 | 4)]);
    assert_eq!(asked(&[vec![], vec![], vec![4]], 1000), [(2, 2)]);
    assert!(asked(&[vec![], vec![], vec![]], 64).is_empty());
    // 0: the other end is gone (POLLHUP); 9: only writable; the bits are counted, not the descriptors.
    assert_eq!(answer(&fds, &[0x10, 0, 4], 4), ([vec![1, 0, 0, 0], vec![0, 2, 0, 0], vec![0; 4]], 2));
    assert_eq!(answer(&fds, &[0, 0, 5], 4).1, 2);
    // An error is for reading and writing, not for exceptions; one closed meanwhile is in all it was asked for.
    assert_eq!(answer(&fds, &[0, 8, 8], 4), ([vec![0, 2, 0, 0], vec![0, 2, 0, 0], vec![0; 4]], 2));
    assert_eq!(answer(&fds, &[0x20, 0x20, 0x20], 4).1, 4);
    // Time is over: empty sets, whatever was asked.
    assert_eq!(answer(&[], &[], 8), ([vec![0; 8], vec![0; 8], vec![0; 8]], 0));
    // A set too short for its descriptor is left as it is.
    assert_eq!(answer(&[(900, 1)], &[1], 8).1, 0);
}

#[test]
fn a_time_limit_of_select_follows_linux() {
    use select::limit;
    assert_eq!(limit(1, 5, false), Some(1_000_000_005));
    assert_eq!(limit(1, 5, true), Some(1_000_005_000));
    assert_eq!(limit(0, 0, true), Some(0));
    // Microseconds carry into the seconds, nanoseconds do not.
    assert_eq!(limit(1, 2_500_000, true), Some(3_500_000_000));
    assert_eq!(limit(0, 1_000_000_000, false), None);
    for micro in [false, true] {
        assert_eq!(limit(-1, 0, micro), None);
        assert_eq!(limit(0, -1, micro), None);
        assert_eq!(limit(i64::MAX, 0, micro), Some(u64::MAX));
    }
    assert_eq!(limit(i64::MAX, i64::MAX, true), None);
}

/// A file as epoll's sets look at it, and what they say of it.
struct Watched {
    set: epoll::Set<std::cell::Cell<epoll::Look>>,
    file: std::rc::Rc<std::cell::Cell<epoll::Look>>,
}
impl Watched {
    fn new(mask: u32) -> Watched {
        let mut w = Watched { set: Default::default(), file: Default::default() };
        w.set.control(1, 5, &w.file, mask, 50, false).unwrap();
        w
    }
    fn is(&self, change: impl Fn(&mut epoll::Look)) -> &Watched {
        let mut look = self.file.get();
        change(&mut look);
        self.file.set(look);
        self
    }
    fn says(&mut self) -> u32 {
        let said = self.set.collect(9, |f| f.get());
        assert!(said.len() < 2 && said.iter().all(|s| s.1 == 50));
        said.first().map_or(0, |s| s.0)
    }
}
const EPOLLET: u32 = 1 << 31;
const IN: u32 = 1;
const OUT: u32 = 4;
const HUP: u32 = 0x10;
const RDHUP: u32 = 0x2000;

#[test]
fn an_edge_of_epoll_is_told_once_and_again_after_something_happened() {
    let mut w = Watched::new(IN | OUT | EPOLLET);
    // Room to write from the start.
    w.is(|f| f.ready = OUT);
    assert_eq!((w.says(), w.says()), (OUT, 0));
    // The writer found no room, and before anyone looked there was some again.
    w.is(|f| f.full += 1);
    assert_eq!((w.says(), w.says()), (OUT, 0));
    // The same, looked at while it was full.
    w.is(|f| (f.full, f.ready) = (f.full + 1, 0));
    assert_eq!(w.says(), 0);
    w.is(|f| f.ready = OUT);
    assert_eq!((w.says(), w.says()), (OUT, 0));
    // Bytes came, and with them everything it is ready for is said.
    w.is(|f| (f.came, f.ready) = (3, IN | OUT));
    assert_eq!((w.says(), w.says()), (IN | OUT, 0));
    // More, though the first were not read; reading alone is no news.
    w.is(|f| f.came = 6);
    assert_eq!((w.says(), w.says()), (IN | OUT, 0));
    // All was read (a read found nothing), and as much came again.
    w.is(|f| f.dry += 1);
    assert_eq!((w.says(), w.says()), (IN | OUT, 0));
    // The input ends: who did not ask for EPOLLRDHUP hears of input.
    w.is(|f| f.ready |= RDHUP);
    assert_eq!((w.says(), w.says()), (IN | OUT, 0));
    // A hangup is told unasked, and once, however long it lasts.
    w.is(|f| f.ready |= HUP);
    assert_eq!((w.says(), w.says()), (IN | OUT | HUP, 0));
    // A change begins anew, and level by level all is said each time.
    w.set.control(3, 5, &w.file.clone(), OUT | EPOLLET, 50, false).unwrap();
    assert_eq!((w.says(), w.says()), (OUT | HUP, 0));
    w.set.control(3, 5, &w.file.clone(), IN, 50, false).unwrap();
    assert_eq!((w.says(), w.says()), (IN | HUP, IN | HUP));
    // EPOLLONESHOT: once, not even a hangup after that, until it is set again.
    w.set.control(3, 5, &w.file.clone(), IN | 1 << 30, 50, false).unwrap();
    assert_eq!((w.says(), w.says()), (IN | HUP, 0));
    w.set.control(3, 5, &w.file.clone(), IN | 1 << 30, 50, false).unwrap();
    assert_eq!(w.says(), IN | HUP);
}

#[test]
fn an_entry_of_epoll_is_a_number_and_its_file() {
    use std::{cell::Cell, rc::Rc};
    let file = |ready| Rc::new(Cell::new(epoll::Look { ready, ..Default::default() }));
    let (a, b, c) = (file(IN), file(IN), file(IN));
    let mut set = epoll::Set::default();
    let add = |set: &mut epoll::Set<_>, op, fd, f: &Rc<_>, data| set.control(op, fd, f, IN, data, false);
    assert_eq!(add(&mut set, 1, 3, &a, 1), Ok(()));
    assert_eq!(add(&mut set, 1, 3, &a, 1), Err(-17));
    // A copy of the descriptor is an entry of its own.
    assert_eq!(add(&mut set, 1, 4, &a, 2), Ok(()));
    assert_eq!((add(&mut set, 2, 5, &a, 0), add(&mut set, 3, 3, &b, 0), add(&mut set, 4, 3, &a, 0)), (Err(-2), Err(-2), Err(-22)));
    // Number 3 is another file's now, and the first is still open as 4.
    assert_eq!(add(&mut set, 1, 3, &b, 3), Ok(()));
    let data = |said: Vec<(u32, u64)>| said.into_iter().map(|s| s.1).collect::<Vec<_>>();
    assert_eq!(data(set.collect(9, |f| f.get())), [1, 2, 3]);
    // Closed everywhere: gone, without a word to epoll.
    drop(a);
    assert_eq!(data(set.collect(9, |f| f.get())), [3]);
    // No room for more; what is there can be changed.
    assert_eq!(set.control(1, 6, &c, IN, 6, true), Err(-12));
    assert_eq!(set.control(3, 3, &b, IN, 4, true), Ok(()));
    // One at a time, each has its turn.
    assert_eq!(add(&mut set, 1, 6, &c, 6), Ok(()));
    let turns: Vec<_> = (0..4).flat_map(|_| data(set.collect(1, |f| f.get()))).collect();
    assert_eq!(turns, [4, 6, 4, 6]);
}

/// A file that may be the end of a connection, and tells when it is closed.
struct End {
    reads: Option<rights::Queue<End>>,
    closed: std::rc::Rc<std::cell::Cell<usize>>,
}
impl Drop for End {
    fn drop(&mut self) {
        self.closed.set(self.closed.get() + 1);
        if let Some(q) = self.reads.take() {
            rights::close(&q, |f| f.reads.clone());
        }
    }
}
struct Connections {
    all: rights::Queues<End>,
    closed: std::rc::Rc<std::cell::Cell<usize>>,
}
type Held = std::rc::Rc<End>;
impl Connections {
    fn new() -> Connections {
        Connections { all: Default::default(), closed: Default::default() }
    }
    fn file(&self, reads: Option<rights::Queue<End>>) -> Held {
        std::rc::Rc::new(End { reads, closed: self.closed.clone() })
    }
    fn pair(&self) -> (Held, Held) {
        (self.file(Some(Default::default())), self.file(Some(Default::default())))
    }
    /// `file` goes to whoever reads at `to`.
    fn send(&mut self, to: &Held, file: &Held) {
        self.all.send(to.reads.as_ref().unwrap(), vec![file.clone()], 5);
    }
    /// Descriptors that were lost, closed now, and how many files have closed in all.
    fn collect(&mut self) -> (usize, usize) {
        let lost = self.all.lost(|f| f.reads.clone());
        let n = lost.iter().map(|b| b.files.len()).sum();
        drop(lost);
        (n, self.closed.get())
    }
}

#[test]
fn descriptors_nobody_can_take_any_more_are_closed() {
    // In its own connection, and two in each other, with a file beside them.
    let mut c = Connections::new();
    let ((_a, b), (_c, d), (_e, f), file) = (c.pair(), c.pair(), c.pair(), c.file(None));
    c.send(&b, &b);
    c.send(&b, &file);
    c.send(&d, &f);
    c.send(&f, &d);
    c.send(&f, &file);
    drop(file);
    assert_eq!((c.collect(), c.all.count(5), c.all.count(6)), ((0, 0), 5, 0), "programs hold them");
    drop(b);
    assert_eq!(c.collect(), (2, 1), "b; the file is in the other one still");
    let again = d.clone();
    drop((d, f));
    assert_eq!(c.collect(), (0, 1), "one of the two is held twice, and once is enough");
    drop(again);
    assert_eq!((c.collect(), c.all.count(5)), ((3, 4), 0));
    // On its way to somebody who can take it: with all that is in it.
    let ((_g, h), (_i, j), file) = (c.pair(), c.pair(), c.file(None));
    c.send(&h, &j);
    c.send(&j, &file);
    c.send(&j, &h);
    drop((j, file));
    assert_eq!(c.collect(), (0, 4));
    drop(h);
    assert_eq!(c.collect(), (3, 7));
}

#[test]
fn a_socket_that_closes_closes_what_it_held() {
    // Each connection holds the one before, more of them than a small stack has room for.
    let chain = || {
        let mut c = Connections::new();
        let mut last = c.file(None);
        for _ in 0..4000 {
            let next = c.file(Some(Default::default()));
            c.send(&next, &last);
            last = next;
        }
        assert_eq!((c.all.count(5), c.closed.get()), (4000, 0));
        drop(last);
        assert_eq!(c.closed.get(), 4001);
    };
    std::thread::Builder::new().stack_size(128 << 10).spawn(chain).unwrap().join().unwrap();
}
