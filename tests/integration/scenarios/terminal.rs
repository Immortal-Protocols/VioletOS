//! Pseudo-terminals (runtime/open/pty.rs) with the processes, signals, waits
//! and limits they are joined with: a shell that runs jobs in a terminal's
//! window. What one terminal does byte for byte is in
//! runtime/open/tests/pty_host.rs. `Window` is the stand-in for tty.rs, which
//! needs the runtime's system calls; the program abi64 in
//! targets/qemu/test_system.py runs the real one.
use crate::open::lifecycle::{self, pipe_room};
use crate::open::pty::{self, Answer, Caller, End, PairRef, Ptys, To};
use crate::open::signal::{self, Disposition, Kin, Process};
use crate::open::waitset::{Due, WaitSet, Who};
use alloc::rc::Rc;
use alloc::vec::Vec;

const SIGHUP: u32 = 1;
const SIGINT: u32 = 2;
const SIGCONT: u32 = 18;
const SIGWINCH: u32 = 28;
const TIOCSPGRP: u32 = 0x5410;
const TIOCSWINSZ: u32 = 0x5414;
const TIOCSPTLCK: u32 = 0x4004_5431;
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
        let pair = ptys.make(WINDOW).unwrap();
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
    /// What /proc/PID/stat says of the terminal and the group in front.
    fn stat(&self, pid: u32) -> Vec<i64> {
        let p = self.table.iter().find(|p| p.pid == pid).unwrap();
        let stat = signal::stat_line(p, "it", 'S', 1, self.ptys.stat(&self.caller(pid)));
        stat.rsplit(") ").next().unwrap().split(' ').skip(4).take(2).map(|n| n.parse().unwrap()).collect()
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
    assert_eq!(w.stat(103), [i64::from(pty::device(0)), i64::from(SHELL)]);
    assert_eq!(w.ioctl(End::Slave, SHELL, TIOCSPGRP, &102u32.to_le_bytes()), Answer::Value(0));
    assert_eq!(w.stat(SHELL), [i64::from(pty::device(0)), 102]);
    assert_eq!(w.stat(WINDOW), [0, -1], "the window's own terminal is another matter");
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
    let pairs: Vec<PairRef> = (0..pty::MAX_OF_TREE).map(|_| ptys.make(SHELL).unwrap()).collect();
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
