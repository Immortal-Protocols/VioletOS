//! Linux signals and process bookkeeping for open apps, as plain data and
//! functions with no kernel calls, so tests/abi_host.rs runs them on the host.
//! syscall.rs ("signals, processes") does the delivery with seL4.
//!
//! How a handler runs (README, "Signals"): the runtime writes a Linux ARM
//! rt_sigframe (siginfo, then a ucontext whose register space has the VFP
//! block musl and the kernel use) on the app's stack or its alternate stack,
//! and starts the thread at the signal gate, ARM code in the runtime's
//! trampoline page: it stores r8-r12 and d0-d31/FPSCR into the frame (the
//! runtime cannot reach another thread's VFP registers), calls the handler,
//! loads them back from the frame (so a handler that edits the context is
//! obeyed) and calls rt_sigreturn. The libc's sa_restorer is not used.
use super::vma::Va;
use alloc::boxed::Box;
use alloc::vec::Vec;

pub const SIGHUP: u32 = 1;
pub const SIGILL: u32 = 4;
pub const SIGTRAP: u32 = 5;
pub const SIGBUS: u32 = 7;
pub const SIGFPE: u32 = 8;
pub const SIGKILL: u32 = 9;
pub const SIGSEGV: u32 = 11;
pub const SIGALRM: u32 = 14;
pub const SIGCHLD: u32 = 17;
pub const SIGCONT: u32 = 18;
pub const SIGSTOP: u32 = 19;
pub const NSIG: u32 = 64;

pub const SIG_DFL: Va = 0;
pub const SIG_IGN: Va = 1;
pub const SA_NOCLDSTOP: u32 = 1;
pub const SA_NOCLDWAIT: u32 = 2;
pub const SA_ONSTACK: u32 = 0x0800_0000;
pub const SA_RESTART: u32 = 0x1000_0000;
pub const SA_NODEFER: u32 = 0x4000_0000;
pub const SA_RESETHAND: u32 = 0x8000_0000;
pub const SS_ONSTACK: u32 = 1;
pub const SS_DISABLE: u32 = 2;
pub const MINSIGSTKSZ: u32 = 2048;

pub const SI_USER: i32 = 0;
pub const SI_KERNEL: i32 = 0x80;
pub const SI_TIMER: i32 = -2;
pub const SI_TKILL: i32 = -6;
pub const SEGV_MAPERR: i32 = 1;
pub const SEGV_ACCERR: i32 = 2;
pub const BUS_ADRALN: i32 = 1;
pub const BUS_ADRERR: i32 = 2;
pub const ILL_ILLOPC: i32 = 1;
pub const CLD_EXITED: i32 = 1;
pub const CLD_KILLED: i32 = 2;
pub const CLD_DUMPED: i32 = 3;
pub const CLD_STOPPED: i32 = 5;
pub const CLD_CONTINUED: i32 = 6;

/// The bit of `sig` in a signal set (0 outside 1..=64).
pub fn bit(sig: u32) -> u64 {
    if (1..=NSIG).contains(&sig) { 1 << (sig - 1) } else { 0 }
}
pub const UNBLOCKABLE: u64 = (1 << (SIGKILL - 1)) | (1 << (SIGSTOP - 1));
/// Faults the hardware raises: taken before any other pending signal.
const SYNCHRONOUS: u64 = (1 << 3) | (1 << 4) | (1 << 6) | (1 << 7) | (1 << 10) | (1 << 30);

/// A signal action. The handler and restorer are app addresses, whole for
/// either ABI (an AArch64 handler lies above 4 GiB, vma::Layout64).
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Action {
    pub handler: Va,
    pub flags: u32,
    pub restorer: Va,
    pub mask: u64,
}

/// One pending signal: what siginfo says (si_code, then three words whose
/// meaning depends on it: pid/uid, the fault address, timer id/overrun/value,
/// a child's pid/uid/status; all at siginfo offsets 12, 16 and 20).
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Info {
    pub signo: u32,
    pub code: i32,
    pub a: u32,
    pub b: u32,
    pub c: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AltStack {
    pub sp: Va,
    pub size: Va,
    pub flags: u32,
}
impl Default for AltStack {
    fn default() -> Self {
        AltStack { sp: 0, size: 0, flags: SS_DISABLE }
    }
}
impl AltStack {
    pub fn on(&self, sp: Va) -> bool {
        self.flags & SS_DISABLE == 0 && sp > self.sp && sp - self.sp <= self.size
    }
    /// ss_flags as sigaltstack and uc_stack report them.
    pub fn report(&self, sp: Va) -> u32 {
        if self.flags & SS_DISABLE != 0 { SS_DISABLE } else if self.on(sp) { SS_ONSTACK } else { 0 }
    }
}

/// The alternate stack a thread at `sp` with `current` gets from a stack_t
/// of (ss_sp, flags, size), by sigaltstack's rules (Linux do_sigaltstack):
/// EPERM while on the current one, EINVAL for unknown flags, ENOMEM for a
/// stack under MINSIGSTKSZ, EFAULT for one that would wrap the address space.
/// sigaltstack answers the error; rt_sigreturn (restore_altstack) leaves the
/// stack as it was.
pub fn alt_change(current: AltStack, sp: Va, ss_sp: u64, flags: u32, size: u64) -> Result<AltStack, i32> {
    const EPERM: i32 = -1;
    const EFAULT: i32 = -14;
    const ENOMEM: i32 = -12;
    const EINVAL: i32 = -22;
    if flags & SS_DISABLE == 0 && ss_sp.checked_add(size).is_none() {
        return Err(EFAULT);
    }
    if current.on(sp) {
        return Err(EPERM);
    }
    if flags & !(SS_DISABLE | SS_ONSTACK | 0x8000_0000) != 0 {
        return Err(EINVAL);
    }
    if flags & SS_DISABLE != 0 {
        Ok(AltStack::default())
    } else if size < u64::from(MINSIGSTKSZ) {
        Err(ENOMEM)
    } else {
        Ok(AltStack { sp: ss_sp, size, flags: 0 })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Disposition {
    Ignore,
    Terminate { core: bool },
    /// The process stops until SIGCONT ("stopped processes", below).
    Stop,
    Handle,
}

/// What `sig` does under `a`.
pub fn disposition(a: &Action, sig: u32) -> Disposition {
    if sig == SIGKILL {
        return Disposition::Terminate { core: false };
    }
    if sig == SIGSTOP {
        return Disposition::Stop;
    }
    match a.handler {
        SIG_IGN => Disposition::Ignore,
        SIG_DFL => match sig {
            17 | 18 | 23 | 28 => Disposition::Ignore,
            20 | 21 | 22 => Disposition::Stop,
            3 | 4 | 5 | 6 | 7 | 8 | 11 | 24 | 25 | 31 => Disposition::Terminate { core: true },
            _ => Disposition::Terminate { core: false },
        },
        _ => Disposition::Handle,
    }
}

/// Add `info` to a pending queue. Standard signals (below 32) are pending at
/// most once; real-time ones queue, up to 64 in all. False if dropped.
pub fn queue(q: &mut Vec<Info>, info: Info) -> bool {
    if bit(info.signo) == 0 || (info.signo < 32 && q.iter().any(|p| p.signo == info.signo)) || q.len() >= 64 {
        return false;
    }
    q.push(info);
    true
}
pub fn set_of(q: &[Info]) -> u64 {
    q.iter().fold(0, |s, p| s | bit(p.signo))
}
/// The signal in `q` and `allowed` to deliver next: faults first, then the
/// lowest number (and the oldest instance of it).
pub fn pick(q: &[Info], allowed: u64) -> Option<usize> {
    let ready = set_of(q) & allowed;
    if ready == 0 {
        return None;
    }
    let set = if ready & SYNCHRONOUS != 0 { ready & SYNCHRONOUS } else { ready };
    let sig = set.trailing_zeros() + 1;
    q.iter().position(|p| p.signo == sig)
}
pub fn take(q: &mut Vec<Info>, allowed: u64) -> Option<Info> {
    pick(q, allowed).map(|k| q.remove(k))
}
pub fn discard(q: &mut Vec<Info>, sig: u32) {
    q.retain(|p| p.signo != sig);
}

/// Where a process stands among the others. `fork` and `execve` keep it, but a
/// child has a start of its own and is no reaper.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Kin {
    /// Its process group and session (setpgid, setsid); 0: its own pid, as for
    /// every app the runtime starts.
    pub group: u32,
    pub session: u32,
    /// Descendants that lose their parent become its children
    /// (PR_SET_CHILD_SUBREAPER).
    pub reaper: bool,
    /// It gave up its session's terminal (TIOCNOTTY), and so have those it starts from then on.
    pub apart: bool,
    /// When it started (ns).
    pub born: u64,
    pub umask: Umask,
}
/// The permission bits that files it makes do not get.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Umask(pub u32);
impl Default for Umask {
    fn default() -> Self {
        Umask(0o022)
    }
}

/// Per process: actions, process-directed pending signals, the parent,
/// children (running or zombie), timers, the signal that ended it, and the
/// descriptors to close at exec (`C` is the runtime's record of one).
pub struct Proc<C> {
    pub actions: Box<[Action; 64]>,
    pub pending: Vec<Info>,
    pub ppid: u32,
    pub kin: Kin,
    pub children: Vec<Child>,
    pub timers: Vec<Timer>,
    /// The wait status of the signal that ended the process (0: none).
    pub term: u32,
    pub cloexec: Vec<C>,
    /// The app's own process is stopped (a vfork child's record is its own).
    pub stopped: Option<Stopped>,
    /// Processor time (`Time::ran`) of its threads that ended, and of the children it waited for.
    pub ended: [u64; 2],
    pub children_ran: [u64; 2],
}

pub fn add(to: &mut [u64; 2], ran: [u64; 2]) {
    (to[0], to[1]) = (to[0].wrapping_add(ran[0]), to[1].wrapping_add(ran[1]));
}
/// The processor time of a thread (procfs.rs `Cores` keeps it).
#[derive(Default, Clone, Copy)]
pub struct Time {
    /// Its own, and that of the runtime in its calls (ns).
    pub ran: [u64; 2],
    pub core: usize,
    /// It wants to run: what its core had given each thread when that began.
    pub since: Option<u64>,
}

impl<C: Clone> Proc<C> {
    pub fn new(ppid: u32) -> Self {
        Proc { actions: Box::new([Action::default(); 64]), pending: Vec::new(), ppid, kin: Kin::default(), children: Vec::new(), timers: Vec::new(), term: 0, cloexec: Vec::new(), stopped: None, ended: [0; 2], children_ran: [0; 2] }
    }
    pub fn action(&self, sig: u32) -> Action {
        if bit(sig) == 0 { Action::default() } else { self.actions[sig as usize - 1] }
    }
    /// Set an action (callers refuse SIGKILL and SIGSTOP). A signal that is
    /// now ignored is discarded from the process queue (the caller does the
    /// threads' queues with `discard`).
    pub fn set_action(&mut self, sig: u32, mut a: Action) {
        if bit(sig) == 0 {
            return;
        }
        a.mask &= !UNBLOCKABLE;
        self.actions[sig as usize - 1] = a;
        if disposition(&a, sig) == Disposition::Ignore {
            discard(&mut self.pending, sig);
        }
    }
    /// What fork gives the child: the same actions and close-on-exec records,
    /// nothing pending, no children, no timers; it runs.
    pub fn fork_copy(&self, ppid: u32) -> Self {
        Proc { actions: self.actions.clone(), pending: Vec::new(), ppid, kin: Kin::default(), children: Vec::new(), timers: Vec::new(), term: 0, cloexec: self.cloexec.clone(), stopped: None, ended: [0; 2], children_ran: [0; 2] }
    }
    /// A thread of the process ended: its time stays the process's.
    pub fn thread_ended(&mut self, time: &Time) {
        add(&mut self.ended, time.ran);
    }
    /// Child `k` has ended, after `ran` of processor time: a zombie until a
    /// wait takes it, or nothing at all if SIGCHLD is ignored. The signal that
    /// its end sends (0: none).
    pub fn child_ended(&mut self, k: usize, status: u32, ran: [u64; 2]) -> u32 {
        let a = self.action(SIGCHLD);
        let c = &mut self.children[k];
        let signo = c.exit_signal;
        (c.status, c.change, c.ran) = (Some(status), None, ran);
        if signo == SIGCHLD && (a.handler == SIG_IGN || a.flags & SA_NOCLDWAIT != 0) {
            self.children.remove(k);
        }
        signo
    }
    /// A wait with `options` heard the news of child `k`, which nobody hears
    /// again unless it was only a look: a zombie goes, and its processor time
    /// is its parent's from here on.
    pub fn waited(&mut self, k: usize, options: u32) -> Child {
        let c = self.children[k];
        if options & WNOWAIT == 0 {
            self.children[k].change = None;
            if c.status.is_some() {
                add(&mut self.children_ran, c.ran);
                self.children.remove(k);
            }
        }
        c
    }
    /// What survives exec: caught signals go back to their default action,
    /// ignored ones stay ignored; POSIX timers are deleted (the interval
    /// timer stays); pending signals and children stay.
    pub fn exec_reset(&mut self) {
        for a in self.actions.iter_mut() {
            if a.handler != SIG_IGN {
                *a = Action::default();
            }
        }
        self.timers.retain(|t| t.id == ITIMER);
        self.cloexec.clear();
    }
}

/// What a thread in Wait::Signal waits for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WaitFor {
    None,
    /// pause or sigsuspend: any handled signal ends it with EINTR.
    Suspend,
    /// sigtimedwait: a signal in `set` is taken and its siginfo written to `info`.
    Set { set: u64, info: Va },
    /// wait4/waitid on children matching `pid` (as wait4's argument).
    /// (`status` and `rusage`: app addresses, 0 for none.)
    Child { pid: i32, status: Va, options: u32, waitid: bool, rusage: Va },
    /// The parent of a vfork child, until the child calls execve or exits.
    Vfork { child: u32 },
}

pub struct Thread<V> {
    pub blocked: u64,
    pub pending: Vec<Info>,
    pub alt: AltStack,
    pub waiting: WaitFor,
    /// The thread's own mask while a call waits with another (`wait_with`),
    /// to restore once a handler has run or the call ends without one.
    pub suspend_mask: Option<u64>,
    /// Faults delivered to a handler with no system call between: a handler
    /// that returns without fixing the cause is stopped after FAULT_LIMIT.
    pub faults: u32,
    /// The process identity of a vfork child running in this thread.
    pub vfork: Option<Box<V>>,
    /// A fork on its way through the fork gate: the frame holding the
    /// caller's context and VFP registers, then fork's exit signal, clone
    /// flags, parent and child tid pointers.
    /// A fork through the gate: the frame, exit signal, flags, ptid, ctid.
    pub forking: Option<[Va; 5]>,
    /// Its call waits only because its app is held (parked, or another
    /// process of its owner is frozen): it is made again once released.
    pub held_call: bool,
    pub time: Time,
}
pub const FAULT_LIMIT: u32 = 256;
/// Whether system call `nr` shows the program got past a fault: any but
/// rt_sigreturn, which ends every handler, so a handler that just returns
/// to the same fault keeps counting.
pub fn fault_reset(nr: u32) -> bool {
    nr != 173
}
/// Whether a data abort's fault status (DFSR) is an alignment fault, in the
/// short-descriptor format (FS 0b00001) or LPAE's (status 0b100001).
pub fn alignment_fault(fsr: u32) -> bool {
    if fsr & (1 << 9) != 0 { fsr & 0x3f == 0x21 } else { (fsr & 0xf) | (fsr >> 6 & 0x10) == 1 }
}
/// Children, running or zombie, a process may have: fork and vfork return
/// EAGAIN beyond this until it reaps some (each costs the runtime's heap).
pub const MAX_CHILDREN: usize = 64;
pub fn room_for_child(children: &[Child]) -> bool {
    children.len() < MAX_CHILDREN
}

impl<V> Thread<V> {
    /// A new thread inherits its creator's mask and nothing else.
    pub fn new(blocked: u64) -> Self {
        Thread { blocked: blocked & !UNBLOCKABLE, pending: Vec::new(), alt: AltStack::default(), waiting: WaitFor::None, suspend_mask: None, faults: 0, vfork: None, forking: None, held_call: false, time: Time::default() }
    }
    /// Wait with `mask`, as sigsuspend, ppoll and epoll_pwait are asked to.
    pub fn wait_with(&mut self, mask: u64) {
        self.suspend_mask = Some(self.blocked);
        self.blocked = mask & !UNBLOCKABLE;
    }
    /// The call is answered, and no handler has taken the mask (its frame
    /// restores it then).
    pub fn waited(&mut self) {
        if let Some(own) = self.suspend_mask.take() {
            self.blocked = own;
        }
    }
}

/// sigprocmask: the new mask from `how` (block, unblock, set) and `set`.
pub fn mask_change(old: u64, how: u32, set: u64) -> Option<u64> {
    let new = match how {
        0 => old | set,
        1 => old & !set,
        2 => set,
        _ => return None,
    };
    Some(new & !UNBLOCKABLE)
}
/// The mask while a handler for `sig` runs.
pub fn handler_mask(blocked: u64, a: &Action, sig: u32) -> u64 {
    let own = if a.flags & SA_NODEFER != 0 { 0 } else { bit(sig) };
    (blocked | a.mask | own) & !UNBLOCKABLE
}

// ---- the signal frame (Linux arch/arm rt_sigframe) ----

/// siginfo (128 bytes), ucontext (744), retcode (16).
pub const FRAME: u32 = 888;
pub const UC: usize = 128;
/// uc_mcontext (struct sigcontext): trap_no, error_code, oldmask, r0..r10,
/// fp, ip, sp, lr, pc, cpsr, fault_address.
pub const MCONTEXT: usize = UC + 20;
pub const R0: usize = MCONTEXT + 12;
/// Where the gate stores r8-r12.
pub const R8: usize = R0 + 32;
pub const SIGMASK: usize = UC + 104;
/// uc_regspace: struct vfp_sigframe (magic, size, d0-d31, fpscr, fpexc,
/// fpinst, fpinst2), then a zero word that ends the list.
pub const VFP: usize = UC + 232;
pub const VFP_MAGIC: u32 = 0x5646_5001;
pub const VFP_SIZE: u32 = 288;

/// A thread's registers as a signal frame keeps them.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Context {
    pub r: [u32; 13],
    pub sp: u32,
    pub lr: u32,
    pub pc: u32,
    pub cpsr: u32,
}

/// Fault details for sigcontext: trap_no, error_code (the fault status), the address.
#[derive(Clone, Copy, Default)]
pub struct Trap {
    pub no: u32,
    pub error: u32,
    pub addr: u32,
}

fn put(b: &mut [u8], at: usize, v: u32) {
    b[at..at + 4].copy_from_slice(&v.to_le_bytes());
}
fn get(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// A siginfo_t (sigtimedwait, waitid and the frame).
pub fn siginfo(info: &Info) -> [u8; 128] {
    let mut b = [0u8; 128];
    for (k, v) in [info.signo, 0, info.code as u32, info.a, info.b, info.c].iter().enumerate() {
        put(&mut b, 4 * k, *v);
    }
    b
}

/// The frame bytes; `alt` fills uc_stack. The VFP registers (and r8-r12
/// when they are not known) are left for the gate to store.
pub fn encode(ctx: &Context, info: &Info, mask: u64, alt: &AltStack, trap: &Trap) -> Vec<u8> {
    let mut b = alloc::vec![0u8; FRAME as usize];
    b[..128].copy_from_slice(&siginfo(info));
    // (An AArch32 frame: its app's addresses are 32-bit, so these are whole.)
    put(&mut b, UC + 8, alt.sp as u32);
    put(&mut b, UC + 12, alt.report(ctx.sp.into()));
    put(&mut b, UC + 16, alt.size.min(u64::from(u32::MAX)) as u32);
    put(&mut b, MCONTEXT, trap.no);
    put(&mut b, MCONTEXT + 4, trap.error);
    put(&mut b, MCONTEXT + 8, mask as u32);
    for (k, v) in ctx.r.iter().chain([ctx.sp, ctx.lr, ctx.pc, ctx.cpsr, trap.addr].iter()).enumerate() {
        put(&mut b, R0 + 4 * k, *v);
    }
    put(&mut b, SIGMASK, mask as u32);
    put(&mut b, SIGMASK + 4, (mask >> 32) as u32);
    put(&mut b, VFP, VFP_MAGIC);
    put(&mut b, VFP + 4, VFP_SIZE);
    b
}

/// Read back a ucontext (`uc` is the 744 bytes at frame + 128): the
/// registers, the signal mask and uc_stack.
pub fn decode(uc: &[u8]) -> Option<(Context, u64, AltStack)> {
    if uc.len() < SIGMASK + 8 - UC {
        return None;
    }
    let w = |at: usize| get(uc, at - UC);
    let mut ctx = Context::default();
    for k in 0..13 {
        ctx.r[k] = w(R0 + 4 * k);
    }
    ctx.sp = w(R0 + 52);
    ctx.lr = w(R0 + 56);
    ctx.pc = w(R0 + 60);
    ctx.cpsr = w(R0 + 64);
    let mask = (u64::from(w(SIGMASK)) | u64::from(w(SIGMASK + 4)) << 32) & !UNBLOCKABLE;
    let alt = AltStack { sp: w(UC + 8).into(), flags: w(UC + 12), size: w(UC + 16).into() };
    Some((ctx, mask, alt))
}

/// Where the frame goes: below `sp`, or at the top of the alternate stack
/// for an SA_ONSTACK handler when the thread is not already on it. None if it
/// does not fit there (the thread is then ended with SIGSEGV, as on Linux).
pub fn place(sp: Va, alt: &AltStack, onstack: bool) -> Option<Va> {
    let switch = onstack && alt.flags & SS_DISABLE == 0 && !alt.on(sp);
    let top = if switch { alt.sp.checked_add(alt.size)? } else { sp };
    let frame = top.checked_sub(FRAME.into())? & !7;
    if (switch || alt.on(sp)) && frame < alt.sp {
        return None;
    }
    Some(frame)
}

/// The CPSR a written context gets: the flags, in user mode (seL4 clears the
/// rest, Thumb included; Thumb code resumes through a trampoline).
pub fn user_cpsr(cpsr: u32) -> u32 {
    (cpsr & 0xf800_0000) | 0x10
}
pub fn thumb(cpsr: u32) -> bool {
    cpsr & 0x20 != 0
}
/// Whether a thread stopped at an arbitrary instruction can take a signal
/// now: a register write would lose the GE flags and a Thumb IT block's
/// state, so with either set the runtime tries again on a later pass.
pub fn async_ok(cpsr: u32) -> bool {
    cpsr & 0x000f_0000 == 0 && (!thumb(cpsr) || cpsr & 0x0600_fc00 == 0)
}

/// The signal gate, ARM code at GATE_OFFSET in the trampoline page. Entered
/// with r0 = signal, r1 = siginfo, r2 = ucontext, r3 = handler, sp = frame.
/// (tests/abi_host.rs checks these words against the frame offsets above.)
pub const GATE_OFFSET: u32 = 0xff00;
pub const GATE: [u32; 21] = [
    0xe28d40c0, // add r4, sp, #192        (R8)
    0xe8841f00, // stm r4, {r8-r12}
    0xe28d4e17, // add r4, sp, #368        (VFP + 8)
    0xeca40b20, // vstmia r4!, {d0-d15}
    0xece40b20, // vstmia r4!, {d16-d31}
    0xeef15a10, // vmrs r5, fpscr
    0xe5845000, // str r5, [r4]
    0xe12fff33, // blx r3
    0xe28d4e17, // add r4, sp, #368
    0xecb40b20, // vldmia r4!, {d0-d15}
    0xecf40b20, // vldmia r4!, {d16-d31}
    0xe5945000, // ldr r5, [r4]
    0xeee15a10, // vmsr fpscr, r5
    0xe28d40c0, // add r4, sp, #192
    0xe8941f00, // ldm r4, {r8-r12}
    0xe3a070ad, // mov r7, #173            (rt_sigreturn)
    0xef000000, // svc #0
    0xe7f000f0, // udf #0
    // The fork helper (FORK_HELPER), called by the gate like a handler: the
    // frame below sp then holds the caller's context and VFP registers, and
    // fork copies them into the child; both return through the gate.
    0xe3a0780f, // mov r7, #0xf0000        (FORK_NR)
    0xef000000, // svc #0
    0xe12fff1e, // bx lr
];
/// The fork helper's address in the trampoline page, and the private call
/// it makes (ARM's __ARM_NR_BASE, which Linux never gives a meaning).
pub const FORK_HELPER: u32 = GATE_OFFSET + 18 * 4;
pub const FORK_NR: u32 = 0xf0000;

// ---- interrupted system calls ----

/// Whether a blocking call (its number and arguments, as in `r`)
/// interrupted by a handler with SA_RESTART is started again (the rest
/// return EINTR, as Linux's poll, select, epoll, sleeps, connect and the
/// signal waits do whatever the flag, and a futex wait with a timeout: it
/// would get its whole time again).
pub fn restarts(r: &[u32; 13], flags: u32) -> bool {
    let (nr, timed) = (r[7], matches!(r[7], 240 | 422) && r[3] != 0);
    flags & SA_RESTART != 0
        && !timed
        && matches!(nr, 3 | 4 | 145 | 146 | 114 | 280 | 240 | 422 | 54 | 285 | 289..=292 | 296 | 297 | 366)
}

// ---- timers ----

/// Timer id of the interval timer (setitimer ITIMER_REAL, alarm).
pub const ITIMER: u32 = u32::MAX;
/// The shortest timer period and first expiry (1 ms): a shorter one would
/// keep the runtime, which runs above every app, from ever sleeping.
pub const TIMER_MIN: u64 = 1_000_000;
/// A requested expiry or period, at least TIMER_MIN (0 stays 0: disarmed, or one-shot).
pub fn timer_ns(v: u64) -> u64 {
    if v == 0 { 0 } else { v.max(TIMER_MIN) }
}
/// A struct itimerval of an app whose long has `word` bytes, in ns: the
/// interval, then the time left. None: Linux's EINVAL.
pub fn itimerval(b: &[u8], word: usize) -> Option<(u64, u64)> {
    let long = |k: usize| -> Option<i64> {
        let b = b.get(k * word..(k + 1) * word)?;
        Some(if word == 8 { i64::from_le_bytes(b.try_into().ok()?) } else { i32::from_le_bytes(b.try_into().ok()?).into() })
    };
    let time = |k: usize| -> Option<u64> {
        let (s, us) = (u64::try_from(long(k)?).ok()?, u64::try_from(long(k + 1)?).ok()?);
        (us < 1_000_000).then(|| s.saturating_mul(1_000_000_000).saturating_add(us * 1000))
    };
    Some((time(0)?, time(2)?))
}
/// The same the other way; its first 4 * `word` bytes are the struct.
pub fn put_itimerval(every: u64, left: u64, word: usize) -> [u8; 32] {
    let mut b = [0; 32];
    for (k, v) in [every / 1_000_000_000, every % 1_000_000_000 / 1000, left / 1_000_000_000, left % 1_000_000_000 / 1000].into_iter().enumerate() {
        b[k * word..(k + 1) * word].copy_from_slice(&v.to_le_bytes()[..word]);
    }
    b
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Timer {
    pub id: u32,
    /// Next expiry (monotonic ns); 0 is disarmed.
    pub at: u64,
    pub every: u64,
    pub sig: u32,
    /// A thread to signal (SIGEV_THREAD_ID), or 0 for the process.
    pub tid: u32,
    pub value: u32,
    pub overrun: u32,
    /// sigev_notify is SIGEV_NONE: it runs but signals nothing.
    pub silent: bool,
    /// The clock timer_create named (TIMER_ABSTIME values are on it).
    pub clock: u32,
}

impl Timer {
    /// At `now`: whether it fired. A periodic timer moves to its next expiry
    /// after `now` and counts the periods it skipped as overruns.
    pub fn expire(&mut self, now: u64) -> bool {
        if self.at == 0 || now < self.at {
            return false;
        }
        if self.every == 0 {
            self.at = 0;
            self.overrun = 0;
        } else {
            // (Arming clamps the period; this keeps a bad one from spinning too.)
            let every = self.every.max(TIMER_MIN);
            let missed = (now - self.at) / every;
            self.overrun = missed.min(i32::MAX as u64) as u32;
            self.at += (missed + 1) * every;
        }
        true
    }
    pub fn left(&self, now: u64) -> u64 {
        if self.at == 0 { 0 } else { self.at.saturating_sub(now).max(1) }
    }
}
/// The next expiry, never sooner than TIMER_MIN after `now`.
pub fn soonest(timers: &[Timer], now: u64) -> Option<u64> {
    timers.iter().filter(|t| t.at != 0).map(|t| t.at.max(now + TIMER_MIN)).min()
}
/// The smallest free timer id.
pub fn free_id(timers: &[Timer]) -> Option<u32> {
    (0..32u32).find(|id| !timers.iter().any(|t| t.id == *id))
}

// ---- children and exit status ----

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Child {
    pub pid: u32,
    /// Its wait status once it has ended (a zombie).
    pub status: Option<u32>,
    /// The signal its end sends the parent (clone's low byte; fork: SIGCHLD).
    pub exit_signal: u32,
    /// Its process group and session, kept here for after it has ended: a
    /// wait on the group, and `ended`.
    pub group: u32,
    pub session: u32,
    /// The wait status of its last stop or SIGCONT, until a wait takes it
    /// (`wait_pick`) or the next change does.
    pub change: Option<u32>,
    /// The processor time (`Time::ran`) it had, once it has ended.
    pub ran: [u64; 2],
}

pub fn exited(code: i32) -> u32 {
    ((code as u32) & 0xff) << 8
}
pub fn signaled(sig: u32, core: bool) -> u32 {
    (sig & 0x7f) | if core { 0x80 } else { 0 }
}
/// The wait status of a child whose parent has ended, for the process that
/// takes it over; None: it runs on. One that is not `there` any more was a
/// vfork child before its execve, a thread of that parent, and went with it.
pub fn orphan_status(c: &Child, there: bool) -> Option<u32> {
    c.status.or_else(|| (!there).then(|| signaled(SIGKILL, false)))
}
/// The wait status of a child that signal `sig` stopped, and of one that went on.
pub fn stopped(sig: u32) -> u32 {
    (sig & 0x7f) << 8 | 0x7f
}
pub const CONTINUED: u32 = 0xffff;
/// SIGCHLD's si_code and si_status for a wait status.
pub fn child_code(status: u32) -> (i32, u32) {
    if status == CONTINUED {
        (CLD_CONTINUED, SIGCONT)
    } else if status & 0x7f == 0x7f {
        (CLD_STOPPED, (status >> 8) & 0xff)
    } else if status & 0x7f == 0 {
        (CLD_EXITED, (status >> 8) & 0xff)
    } else {
        (if status & 0x80 != 0 { CLD_DUMPED } else { CLD_KILLED }, status & 0x7f)
    }
}

pub const WNOHANG: u32 = 1;
/// WUNTRACED; waitid calls it WSTOPPED.
pub const WUNTRACED: u32 = 2;
pub const WEXITED: u32 = 4;
pub const WCONTINUED: u32 = 8;
pub const WNOWAIT: u32 = 0x0100_0000;
/// The options of wait4 (which always reports an end) or waitid, as
/// `wait_pick` takes them; None: EINVAL. (The top three bits, __WALL and its
/// like, say which kinds of children: there is one kind here.)
pub fn wait_options(options: u32, waitid: bool) -> Option<u32> {
    let kinds = WUNTRACED | WCONTINUED;
    let known = 0xe000_0000 | WNOHANG | kinds | if waitid { WEXITED | WNOWAIT } else { 0 };
    let options = (options & !known == 0).then_some(if waitid { options } else { options | WEXITED })?;
    (options & (WEXITED | kinds) != 0).then_some(options)
}

/// wait4's choice among `children` for argument `pid`: any (-1), the caller's
/// process group `group` (0), that child, or the process group -pid; of those
/// the first with news `options` ask for: which one, and its wait status.
/// Err: no child matches (ECHILD), as for one that ended when only stops are
/// asked for. Ok(None): there is one, without news.
pub fn wait_pick(children: &[Child], pid: i32, group: u32, options: u32) -> Result<Option<(usize, u32)>, ()> {
    let matches = |c: &Child| match pid {
        -1 => true,
        0 => c.group == group,
        p if p > 0 => c.pid == p as u32,
        p => c.group == p.unsigned_abs(),
    };
    let mut any = false;
    for (k, c) in children.iter().enumerate().filter(|(_, c)| matches(c)) {
        let (news, asked) = match (c.status, c.change) {
            (Some(ended), _) => (Some(ended), WEXITED),
            (None, Some(CONTINUED)) => (Some(CONTINUED), WCONTINUED),
            (None, stop) => (stop, WUNTRACED),
        };
        any |= c.status.is_none() || options & WEXITED != 0;
        if let Some(status) = news.filter(|_| options & asked != 0) {
            return Ok(Some((k, status)));
        }
    }
    if any { Ok(None) } else { Err(()) }
}

/// The kill rule: a process may signal itself and its descendants only.
/// `chain` is the target's ancestry, parent first.
pub fn may_signal(sender: u32, target: u32, chain: &[u32]) -> bool {
    target == sender || chain.contains(&sender)
}

/// A line of the process table, for the rules below.
#[derive(Clone, Copy, Debug)]
pub struct Process {
    pub pid: u32,
    pub ppid: u32,
    /// `group` and `session` as they are, never 0.
    pub kin: Kin,
}
fn process(table: &[Process], pid: u32) -> Option<&Process> {
    table.iter().find(|p| p.pid == pid)
}
/// The lines of those of `parent`'s children that have ended: each keeps its
/// pid and its group until it is waited for.
pub fn ended(parent: u32, children: &[Child]) -> impl Iterator<Item = Process> + '_ {
    let line = move |c: &Child| Process { pid: c.pid, ppid: parent, kin: Kin { group: c.group, session: c.session, ..Kin::default() } };
    children.iter().filter(|c| c.status.is_some()).map(line)
}
/// The ancestors of `pid` that still run, parent first.
fn ancestry(table: &[Process], pid: u32) -> Vec<u32> {
    let mut chain = Vec::new();
    let mut p = pid;
    while let Some(parent) = process(table, p).and_then(|p| process(table, p.ppid)).filter(|_| chain.len() < table.len()) {
        p = parent.pid;
        chain.push(p);
    }
    chain
}
/// Whom kill with `pid` below 1 reaches, as places in `table`: everything the
/// sender may signal but itself (-1), its process group (0), or group -pid. Of
/// a group only those it may signal, with one exception: a signal that stops
/// goes to all of the sender's own group in its session, as the terminal's ^Z
/// does. An editor in raw mode stops its job so, and what started it waits for
/// it in that job. (Group and session come with fork: they are all of its tree.)
pub fn group_targets(table: &[Process], sender: u32, pid: i32, sig: u32) -> Result<Vec<usize>, i32> {
    let me = process(table, sender).filter(|_| pid != -1 && undoes(sig) == bit(SIGCONT));
    let its_job = |p: &Process| me.is_some_and(|me| (me.kin.group, me.kin.session) == (p.kin.group, p.kin.session));
    let group = if pid == 0 { process(table, sender).map_or(0, |p| p.kin.group) } else { pid.unsigned_abs() };
    let named: Vec<usize> = (0..table.len()).filter(|&k| if pid == -1 { table[k].pid != sender } else { table[k].kin.group == group }).collect();
    let reached: Vec<usize> = named.iter().copied().filter(|&k| its_job(&table[k]) || may_signal(sender, table[k].pid, &ancestry(table, table[k].pid))).collect();
    match (reached.is_empty(), pid == -1 || named.is_empty()) {
        (false, _) => Ok(reached),
        (true, true) => Err(-3), // ESRCH
        (true, false) => Err(-1), // EPERM
    }
}
/// setpgid(pid, group) by `caller`: it, or a child of its, joins a group of
/// the caller's session or leads one of its own. The process and its new group.
pub fn regroup(table: &[Process], caller: u32, pid: u32, group: u32) -> Result<(u32, u32), i32> {
    let pid = if pid == 0 { caller } else { pid };
    let group = if group == 0 { pid } else { group };
    if group > i32::MAX as u32 {
        return Err(-22); // EINVAL
    }
    let (Some(me), Some(it)) = (process(table, caller), process(table, pid)) else { return Err(-3) };
    if pid != caller && it.ppid != caller {
        return Err(-3); // ESRCH
    }
    let known = group == pid || table.iter().any(|p| p.kin.group == group && p.kin.session == me.kin.session);
    if it.kin.group != group && (it.kin.session != me.kin.session || it.kin.session == pid || !known) {
        return Err(-1); // EPERM
    }
    Ok((pid, group))
}
/// Who takes the children of a process whose parent is `ppid`, as it ends: the
/// nearest ancestor that said so (PR_SET_CHILD_SUBREAPER); 0: nobody.
pub fn adopter(table: &[Process], ppid: u32) -> u32 {
    core::iter::once(ppid).chain(ancestry(table, ppid)).find(|&p| process(table, p).is_some_and(|p| p.kin.reaper)).unwrap_or(0)
}

// ---- stopped processes (job control) ----
//
// SIGSTOP, or SIGTSTP, SIGTTIN or SIGTTOU with its default action, stops a
// process: none of its threads runs, its waits are not served and its signals
// stay pending until SIGCONT comes. SIGKILL ends it at once. syscall.rs
// ("stops") suspends the threads; it is one of three reasons to hold an app
// (lifecycle.rs `held`), and the app runs when there is none.

/// A stopped process.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Stopped {
    pub sig: u32,
    /// Since when (ns).
    pub since: u64,
    /// The threads that ran then, suspended until SIGCONT; the others wait in
    /// a call. None: still to be suspended, and its parent to be told.
    pub threads: Option<Vec<usize>>,
}

/// SIGSTOP, SIGTSTP, SIGTTIN and SIGTTOU.
pub const STOPS: u64 = 0xf << (SIGSTOP - 1);
/// What sending `sig` takes from the pending signals of the process, whatever
/// it does with it: a stop signal SIGCONT, and SIGCONT the stop signals.
pub fn undoes(sig: u32) -> u64 {
    if sig == SIGCONT {
        STOPS
    } else if bit(sig) & STOPS != 0 {
        bit(SIGCONT)
    } else {
        0
    }
}

/// Whether process group `group` is orphaned: none of its members has a parent
/// in another group of the session, a shell that would let it go on. The
/// terminal's stop signals do not stop its members (SIGSTOP does).
pub fn orphaned(table: &[Process], group: u32) -> bool {
    !table.iter().any(|p| p.kin.group == group && process(table, p.ppid).is_some_and(|parent| parent.kin.group != group && parent.kin.session == p.kin.session))
}
/// The groups process `gone` leaves orphaned by its end, among its own and
/// those of its `children` (group and session): `table` is what is left, with
/// the children's new parent. Their members get SIGHUP and SIGCONT if one of
/// them is stopped, or nobody ever would let it go on.
pub fn left_orphaned(table: &[Process], gone: &Process, children: &[Child]) -> Vec<u32> {
    let mut groups = Vec::new();
    let outside = process(table, gone.ppid).is_some_and(|parent| parent.kin.group != gone.kin.group && parent.kin.session == gone.kin.session);
    let own = outside.then_some(gone.kin.group);
    for group in own.into_iter().chain(children.iter().filter(|c| c.group != gone.kin.group && c.session == gone.kin.session).map(|c| c.group)) {
        if !groups.contains(&group) && orphaned(table, group) {
            groups.push(group);
        }
    }
    groups
}

/// What becomes at SIGCONT of a call its thread waited in when the process stopped.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AfterStop {
    /// It waits on; a deadline that passed meanwhile ends it.
    GoesOn,
    /// It waits on for the time that was left when the stop came.
    TimeStood,
    /// It returns EINTR, with no handler run.
    Ends,
}
/// The rule of Linux for call `nr` (`timed`: with a time limit; for a socket,
/// its SO_RCVTIMEO or SO_SNDTIMEO), as signal(7) and its restarts have it:
/// epoll_wait, sigtimedwait and a socket with a time limit end; ppoll, pselect
/// and select start again with the time they wrote back; the others go on (so
/// does a read of a socket with a time limit here; Linux ends it too).
pub fn after_stop(nr: u32, timed: bool) -> AfterStop {
    match nr {
        252 | 346 | 177 | 421 => AfterStop::Ends,
        285 | 366 | 289..=292 | 296 | 297 if timed => AfterStop::Ends,
        142 | 335 | 336 | 413 | 414 if timed => AfterStop::TimeStood,
        _ => AfterStop::GoesOn,
    }
}

// ---- execve ----

pub const ARG_STRINGS: usize = 4096;
pub const ARG_BYTES: usize = 256 * 1024;

/// The program line Violet Shield sees for an execve: the program that
/// runs (for a script, its interpreter, then the script), then the
/// arguments after argv[0], which is the caller's to choose and never
/// stands for the program.
pub fn exec_line(program: &str, args: &[alloc::string::String]) -> alloc::string::String {
    let mut line = alloc::string::String::from(program);
    for a in args.iter().skip(1) {
        line.push(' ');
        line.push_str(a);
    }
    line
}

/// A "#!" line: the interpreter and its one optional argument, as Linux
/// splits it. Err if the line is too long or names nothing.
pub fn shebang(image: &[u8]) -> Option<Result<(&str, Option<&str>), ()>> {
    if !image.starts_with(b"#!") {
        return None;
    }
    let end = image.iter().take(256).position(|&b| b == b'\n');
    let Some(end) = end.or((image.len() <= 256).then_some(image.len())) else { return Some(Err(())) };
    let Ok(line) = core::str::from_utf8(&image[2..end]) else { return Some(Err(())) };
    let line = line.trim_matches(|c| c == ' ' || c == '\t' || c == '\r');
    let (interp, arg) = match line.find([' ', '\t']) {
        Some(k) => (&line[..k], Some(line[k..].trim_matches(|c| c == ' ' || c == '\t')).filter(|a| !a.is_empty())),
        None => (line, None),
    };
    if interp.is_empty() { Some(Err(())) } else { Some(Ok((interp, arg))) }
}
