//! Pseudo-terminals (runtime/open/pty.rs) with the processes, signals, waits
//! and limits they are joined with: a shell that runs jobs in a terminal's
//! window. What one terminal does byte for byte is in
//! runtime/open/tests/pty_host.rs. `Window` is the stand-in for tty.rs, which
//! needs the runtime's system calls; the program abi64 in
//! targets/qemu/test_system.py runs the real one.
use crate::open::lifecycle::{self, pipe_room};
use crate::open::pty::{self, Answer, Behind, Caller, End, PairRef, Ptys, To, SIGTTIN, SIGTTOU};
use crate::open::signal::{self, Child, Disposition, Kin, Process};
use crate::open::waitset::{Due, WaitSet, Who};
use alloc::rc::Rc;
use alloc::vec::Vec;

const SIGHUP: u32 = 1;
const SIGINT: u32 = 2;
const SIGCONT: u32 = 18;
const SIGTSTP: u32 = 20;
const SIGWINCH: u32 = 28;
const TIOCSPGRP: u32 = 0x5410;
const TIOCSWINSZ: u32 = 0x5414;
const TIOCSPTLCK: u32 = 0x4004_5431;
const TCSETS: u32 = 0x5402;
const O_RDWR: u32 = 2;
const EAGAIN: i32 = -11;

/// The program with the window (it holds the master), and what it runs.
const WINDOW: u32 = 100;
const SHELL: u32 = 101;

struct Window {
    ptys: Ptys,
    pair: PairRef,
    table: Vec<Process>,
    waits: WaitSet,
}
fn line(pid: u32, ppid: u32, group: u32, session: u32) -> Process {
    Process { pid, ppid, kin: Kin { group, session, ..Kin::default() } }
}
impl Window {
    /// The window and a shell in a session of its own, which opened the slave.
    fn new() -> Window {
        let mut ptys = Ptys::default();
        let pair = ptys.make(WINDOW, 1).unwrap();
        let table = alloc::vec![line(WINDOW, 0, WINDOW, WINDOW), line(SHELL, WINDOW, SHELL, SHELL)];
        let mut w = Window { ptys, pair, table, waits: WaitSet::default() };
        assert_eq!(w.ioctl(End::Master, WINDOW, TIOCSPTLCK, &0u32.to_le_bytes()), Answer::Value(0));
        let (pair, shell) = (w.pair.clone(), w.caller(SHELL));
        w.ptys.open(&pair, &shell, O_RDWR).unwrap();
        assert!(w.pass().is_empty());
        w
    }
    /// tty.rs `tty_caller`.
    fn caller(&self, pid: u32) -> Caller {
        let k = &self.table.iter().find(|p| p.pid == pid).unwrap().kin;
        Caller { pid, group: k.group, session: k.session, apart: k.apart }
    }
    /// tty.rs `tty_ioctl`.
    fn ioctl(&mut self, end: End, pid: u32, request: u32, data: &[u8]) -> Answer {
        let (pair, me, table) = (self.pair.clone(), self.caller(pid), &self.table);
        let session_of = |group: u32| table.iter().find(|p| p.kin.group == group).map(|p| p.kin.session);
        self.ptys.ioctl(&pair, end, &me, true, request, 0, Some(&data[..pty::reads(request)]), &session_of)
    }
    /// fork by the shell, and setpgid of the new process.
    fn start(&mut self, pid: u32, group: u32) {
        self.table.push(line(pid, SHELL, SHELL, SHELL));
        let (pid, group) = signal::regroup(&self.table, SHELL, pid, group).unwrap();
        self.table.iter_mut().find(|p| p.pid == pid).unwrap().kin.group = group;
    }
    /// tty.rs `tty_pass`: who gets which signal.
    fn pass(&mut self) -> Vec<(u32, u32)> {
        let (changed, signals) = self.ptys.settle();
        for pair in &changed {
            self.waits.touch(key(pair));
        }
        let mut got = Vec::new();
        for (to, signo) in signals {
            got.extend(self.table.iter().filter(|p| to == To::Group(p.kin.group) || to == To::Process(p.pid)).map(|p| (p.pid, signo)));
        }
        got
    }
    /// A process ends (syscall.rs `proc_ended`).
    fn end(&mut self, pid: u32) {
        self.table.retain(|p| p.pid != pid);
        self.ptys.ended(pid);
    }
    /// A read by `pid`, or a call that SIGTTOU is about (tty.rs `tty_behind`).
    /// None: it goes on.
    fn asks(&mut self, pid: u32, signo: u32, deaf: bool) -> Option<Behind> {
        let me = self.caller(pid);
        if !self.ptys.is_behind(&self.pair, &me) {
            return None;
        }
        let b = pty::behind(signo, deaf, signal::orphaned(&self.table, me.group));
        if b == Behind::Signal {
            self.pair.borrow_mut().signal(To::Group(me.group), signo);
        }
        (b != Behind::GoesOn).then_some(b)
    }
    /// What /proc/PID/stat says of the terminal and the group in front (proc.rs).
    fn stat(&self, pid: u32) -> (u32, i32) {
        self.ptys.stat(&self.caller(pid))
    }
}
/// tty.rs `key`.
fn key(pair: &PairRef) -> u64 {
    Rc::as_ptr(pair) as *const u8 as usize as u64
}
fn ends(pid_signal: &(u32, u32)) -> bool {
    matches!(signal::disposition(&Default::default(), pid_signal.1), Disposition::Terminate { .. })
}

#[test]
fn a_shell_runs_a_job_in_front_of_its_terminal() {
    let mut w = Window::new();
    // Two programs of one pipeline, in a group that the shell puts in front.
    w.start(102, 0);
    w.start(103, 102);
    assert_eq!(w.stat(103), (pty::device(0), SHELL as i32));
    assert_eq!(w.ioctl(End::Slave, SHELL, TIOCSPGRP, &102u32.to_le_bytes()), Answer::Value(0));
    assert_eq!(w.stat(SHELL), (pty::device(0), 102));
    assert_eq!(w.stat(WINDOW), (0, -1), "the window's own terminal is another matter");
    // ^C is for both of them and not for the shell; it ends them.
    w.pair.borrow_mut().type_in(b"\x03", 0);
    let got = w.pass();
    assert_eq!(got, [(102, SIGINT), (103, SIGINT)]);
    assert!(got.iter().all(ends));
    // The shell's wait for them is over: it takes the terminal back.
    w.end(102);
    w.end(103);
    assert_eq!(w.ioctl(End::Slave, SHELL, TIOCSPGRP, &SHELL.to_le_bytes()), Answer::Value(0));
    // A new size of the window: the shell hears of it, and by default nothing happens.
    assert_eq!(w.ioctl(End::Master, WINDOW, TIOCSWINSZ, &[50, 0, 132, 0, 0, 0, 0, 0]), Answer::Value(0));
    let got = w.pass();
    assert_eq!(got, [(SHELL, SIGWINCH)]);
    assert!(!got.iter().any(ends));
    // The window goes: the shell ends by that, and then what it left in front.
    w.start(104, 0);
    assert_eq!(w.ioctl(End::Slave, SHELL, TIOCSPGRP, &104u32.to_le_bytes()), Answer::Value(0));
    w.pair.borrow_mut().close(End::Master);
    let got = w.pass();
    assert_eq!(got, [(SHELL, SIGHUP), (SHELL, SIGCONT)]);
    assert!(ends(&got[0]));
    w.end(SHELL);
    assert_eq!(w.pass(), [(104, SIGHUP), (104, SIGCONT)]);
}

fn stops(pid_signal: &(u32, u32)) -> bool {
    signal::disposition(&Default::default(), pid_signal.1) == Disposition::Stop
}

#[test]
fn a_shell_stops_a_job_and_lets_it_go_on() {
    let mut w = Window::new();
    let front = |w: &mut Window, by: u32, group: u32| w.ioctl(End::Slave, by, TIOCSPGRP, &group.to_le_bytes());
    // `sort | less`: ^Z stops both, and what was typed before it is gone.
    w.start(102, 0);
    w.start(103, 102);
    assert_eq!(front(&mut w, SHELL, 102), Answer::Value(0));
    w.pair.borrow_mut().type_in(b"half\x1a", 0);
    let got = w.pass();
    assert_eq!(got, [(102, SIGTSTP), (103, SIGTSTP)]);
    assert!(got.iter().all(stops) && !signal::orphaned(&w.table, 102));
    // The shell is behind now. It ignores SIGTTOU, or it could not take its
    // terminal back: nobody of its session would let it go on.
    assert_eq!((w.asks(SHELL, SIGTTOU, false), w.pass()), (Some(Behind::Refused), Vec::new()));
    assert_eq!(w.asks(SHELL, SIGTTOU, true), None);
    assert_eq!(front(&mut w, SHELL, SHELL), Answer::Value(0));
    // `bg`: the one that reads stops again, and the other with it. Nothing is read.
    w.pair.borrow_mut().type_in(b"jobs\r", 0);
    assert_eq!(w.asks(103, SIGTTIN, false), Some(Behind::Signal));
    let got = w.pass();
    assert_eq!(got, [(102, SIGTTIN), (103, SIGTTIN)]);
    assert!(got.iter().all(stops));
    assert_eq!((w.asks(103, SIGTTIN, true), w.pass()), (Some(Behind::Refused), Vec::new()), "one that would not hear it has EIO");
    assert_eq!((w.asks(SHELL, SIGTTIN, false), w.pair.borrow_mut().read(100, None)), (None, Ok(b"jobs\n".to_vec())));
    // `fg`: it reads, however it was stopped, and the shell is behind.
    assert_eq!(front(&mut w, SHELL, 102), Answer::Value(0));
    assert_eq!((w.asks(103, SIGTTIN, false), w.asks(103, SIGTTOU, false)), (None, None));
    // The window has another terminal: nothing here is asked of it.
    assert_eq!((w.asks(WINDOW, SIGTTIN, false), w.asks(WINDOW, SIGTTOU, false)), (None, None));
    // A mode that a program in front sets is set; `stty tostop` is for writes.
    let mut modes = pty::Termios::default();
    assert!(!w.pair.borrow().quiet_behind());
    modes.lflag |= 0o400;
    assert_eq!(w.ioctl(End::Slave, 103, TCSETS, &modes.bytes()), Answer::Value(0));
    assert!(w.pair.borrow().quiet_behind());
}

#[test]
fn a_shell_that_ends_leaves_no_job_stopped() {
    let mut w = Window::new();
    // One job stopped behind, one in front.
    w.start(102, 0);
    w.start(103, 0);
    assert_eq!(w.ioctl(End::Slave, SHELL, TIOCSPGRP, &103u32.to_le_bytes()), Answer::Value(0));
    assert!(![102, 103].iter().any(|&g| signal::orphaned(&w.table, g)));
    let shell = *w.table.iter().find(|p| p.pid == SHELL).unwrap();
    let child = |pid: u32| Child { pid, status: None, exit_signal: signal::SIGCHLD, group: pid, session: SHELL, change: None, ran: [0; 2] };
    w.end(SHELL);
    // The window has them now, which is of another session: nobody would say SIGCONT.
    for p in w.table.iter_mut().filter(|p| p.ppid == SHELL) {
        p.ppid = WINDOW;
    }
    // (`proc_ended`: first what the terminal has to say, then this. A stopped
    // program keeps SIGHUP for SIGCONT, and the two are one.)
    assert_eq!(w.pass(), [(103, SIGHUP)]);
    assert_eq!(signal::left_orphaned(&w.table, &shell, &[child(102), child(103)]), [102, 103]);
    // The terminal is nobody's now: who reads there is not behind.
    assert_eq!((w.stat(102), w.asks(102, SIGTTIN, false)), ((0, -1), None));
}

#[test]
fn a_program_whose_shell_has_gone_is_refused_and_not_stopped() {
    // `(cat &)` in a shell: the one between has ended, and another process of the session is the parent of nobody.
    let mut w = Window::new();
    w.start(102, 0);
    w.table.iter_mut().find(|p| p.pid == 102).unwrap().ppid = WINDOW;
    assert!(signal::orphaned(&w.table, 102));
    assert_eq!((w.asks(102, SIGTTIN, false), w.asks(102, SIGTTOU, false), w.asks(102, SIGTTOU, true)), (Some(Behind::Refused), Some(Behind::Refused), None));
    assert!(w.pass().is_empty());
    // Nor does ^Z stop the shell itself, if it does not ignore it.
    w.pair.borrow_mut().type_in(b"\x1a", 0);
    assert_eq!(w.pass(), [(SHELL, SIGTSTP)]);
    assert!(signal::orphaned(&w.table, SHELL));
}

#[test]
fn a_wait_on_either_end_is_looked_at_when_the_other_does_something() {
    let mut w = Window::new();
    let (shell, window): (Who, Who) = ((1, 0), (0, 0));
    assert!(matches!(w.waits.due(1), Due::All));
    let park = |w: &mut Window| [shell, window].map(|who| w.waits.park(who, Some(&[key(&w.pair)]), None));
    let looked_at = |w: &mut Window| {
        assert!(w.pass().is_empty());
        matches!(w.waits.due(2), Due::Some(who) if who == [window, shell])
    };
    park(&mut w);
    assert!(!looked_at(&mut w), "nothing happened");
    w.pair.borrow_mut().type_in(b"ls\r", 0);
    assert!(w.ptys.unsettled() && looked_at(&mut w));
    assert_eq!(w.pair.borrow_mut().read(100, None), Ok(b"ls\n".to_vec()));
    // Echo, output, and the room that reading it makes.
    let _ = (w.pass(), w.waits.due(2));
    park(&mut w);
    assert_eq!(w.pair.borrow_mut().read_master(100), Ok(b"ls\r\n".to_vec()));
    assert!(looked_at(&mut w));
    park(&mut w);
    assert_eq!(w.pair.borrow_mut().write(b"a.txt\n", 100, true), 6);
    assert!(looked_at(&mut w));
    // The last slave goes.
    park(&mut w);
    w.pair.borrow_mut().close(End::Slave);
    assert!(looked_at(&mut w));
}

#[test]
fn a_program_that_fills_terminals_holds_no_more_than_pipes_let_it() {
    // tty.rs `room`: what nobody reads counts as an app's pipes do.
    let mut ptys = Ptys::default();
    let me = Caller { pid: SHELL, group: SHELL, session: SHELL, apart: false };
    let pairs: Vec<PairRef> = (0..pty::MAX_OF_APP).map(|_| ptys.make(SHELL, 1).unwrap()).collect();
    let held = |pairs: &[PairRef]| pairs.iter().map(|p| p.borrow().held_by(End::Slave)).sum::<usize>();
    for pair in &pairs {
        ptys.ioctl(pair, End::Master, &me, true, TIOCSPTLCK, 0, Some(&[0; 4]), &|_| None);
        ptys.open(pair, &me, O_RDWR).unwrap();
        loop {
            let room = pipe_room(pair.borrow().held_by(End::Slave), held(&pairs), usize::MAX);
            if pair.borrow_mut().write(&[b'\n'; 10_000], room, false) == 0 {
                break;
            }
        }
    }
    let all = held(&pairs);
    assert!((lifecycle::APP_PIPE_SOFT..=lifecycle::APP_PIPE_HARD).contains(&all), "{all}");
    // One that is read has room again.
    assert_eq!(pairs[0].borrow_mut().read_master(1 << 20).map(|b| b.len()), Ok(pty::OUT_CAP));
    assert_eq!(pairs[0].borrow_mut().read_master(1), Err(EAGAIN));
    assert!(pipe_room(0, held(&pairs), usize::MAX) >= lifecycle::PIPE_BUF);
}
