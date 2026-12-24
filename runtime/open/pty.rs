//! Pseudo-terminals: what /dev/ptmx, /dev/pts/N and /dev/tty do. A program
//! that shows others in a window holds the master and types there; the
//! program inside has the slave as its terminal. Between them is Linux's line
//! discipline (n_tty): line editing, echo, ^C, raw mode, output processing.
//! It follows Linux byte for byte, checked by one program run on both.
//!
//! Plain data and functions with no kernel calls: tests/pty_host.rs. The
//! joins with descriptors, processes and signals are in tty.rs. Signals to
//! send and waits to look at again are left in the pair (`signals`,
//! `changed`) for tty.rs, which takes them once nothing here is borrowed.
//!
//! Not here: packet mode (TIOCPKT), PARMRK, ISTRIP, IUCLC, OLCUC.
use alloc::collections::VecDeque;
use alloc::rc::Rc;
use alloc::vec::Vec;
use core::cell::RefCell;

/// Pairs there may be, and that one app may hold with all its processes: each
/// may keep OUT_CAP of the runtime's heap.
pub const MAX_PAIRS: usize = 64;
pub const MAX_OF_APP: usize = 32;
/// The longest line, and all a program finds typed ahead (N_TTY_BUF_SIZE).
const LINE: usize = 4096;
/// What was typed past that waits here, not looked at yet, as in Linux's
/// buffer between the two ends: then the writer waits.
const PENDING: usize = 8192;
/// The most one write to the master takes: some keys cost as much as the
/// line is long, and other programs' calls wait meanwhile.
pub const SLICE: usize = 4096;
/// What the program wrote and the master has not read, at most (a pipe's capacity).
pub const OUT_CAP: usize = 64 << 10;
/// Of that, what a flush leaves: Linux flushes what the master's end has not taken in yet.
const TAKEN: usize = LINE - 1;
/// Echo that waits for room in the output. More is dropped.
const ECHO_CAP: usize = 4000;
/// Room for the longest thing one byte becomes (a tab as spaces).
const ONE: usize = 8;

const EPERM: i32 = -1;
const ESRCH: i32 = -3;
const EIO: i32 = -5;
const EAGAIN: i32 = -11;
const EFAULT: i32 = -14;
const EINVAL: i32 = -22;
const ENOTTY: i32 = -25;
const ENOSPC: i32 = -28;

pub const SIGHUP: u32 = 1;
pub const SIGINT: u32 = 2;
pub const SIGQUIT: u32 = 3;
pub const SIGCONT: u32 = 18;
pub const SIGTSTP: u32 = 20;
pub const SIGTTIN: u32 = 21;
pub const SIGTTOU: u32 = 22;
pub const SIGWINCH: u32 = 28;

const O_WRONLY: u32 = 1;
const O_ACCMODE: u32 = 3;
const O_NOCTTY: u32 = 0o400;

// The modes, as asm-generic/termbits.h has them.
const IGNCR: u32 = 0o200;
const ICRNL: u32 = 0o400;
const INLCR: u32 = 0o100;
const IXON: u32 = 0o2000;
const IXANY: u32 = 0o4000;
const IUTF8: u32 = 0o40000;
const OPOST: u32 = 0o1;
const ONLCR: u32 = 0o4;
const OCRNL: u32 = 0o10;
const ONOCR: u32 = 0o20;
const ONLRET: u32 = 0o40;
const XTABS: u32 = 0o14000;
const CS8: u32 = 0o60;
const CREAD: u32 = 0o200;
const PARENB: u32 = 0o400;
const CBAUD: u32 = 0o10017;
const BOTHER: u32 = 0o10000;
const ISIG: u32 = 0o1;
const ICANON: u32 = 0o2;
const ECHO: u32 = 0o10;
const ECHOE: u32 = 0o20;
const ECHOK: u32 = 0o40;
const ECHONL: u32 = 0o100;
const NOFLSH: u32 = 0o200;
const TOSTOP: u32 = 0o400;
const ECHOCTL: u32 = 0o1000;
const ECHOPRT: u32 = 0o2000;
const ECHOKE: u32 = 0o4000;
const IEXTEN: u32 = 0o100000;

// Places in c_cc.
const VINTR: usize = 0;
const VQUIT: usize = 1;
const VERASE: usize = 2;
const VKILL: usize = 3;
const VEOF: usize = 4;
const VTIME: usize = 5;
const VMIN: usize = 6;
const VSTART: usize = 8;
const VSTOP: usize = 9;
const VSUSP: usize = 10;
const VEOL: usize = 11;
const VREPRINT: usize = 12;
const VWERASE: usize = 14;
const VLNEXT: usize = 15;
const VEOL2: usize = 16;

/// struct termios as the ioctls have it, the same for both ABIs, and termios2 with its speeds.
const TERMIOS: usize = 36;
const TERMIOS2: usize = 44;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Termios {
    pub iflag: u32,
    pub oflag: u32,
    pub cflag: u32,
    pub lflag: u32,
    pub line: u8,
    pub cc: [u8; 19],
    pub ispeed: u32,
    pub ospeed: u32,
}
impl Default for Termios {
    fn default() -> Termios {
        Termios {
            iflag: ICRNL | IXON,
            oflag: OPOST | ONLCR,
            cflag: 0o17 | CS8 | CREAD, // B38400
            lflag: ISIG | ICANON | ECHO | ECHOE | ECHOK | ECHOCTL | ECHOKE | IEXTEN,
            line: 0,
            cc: [3, 0x1c, 0x7f, 0x15, 4, 0, 1, 0, 0x11, 0x13, 0x1a, 0, 0x12, 0x0f, 0x17, 0x16, 0, 0, 0],
            ispeed: 38400,
            ospeed: 38400,
        }
    }
}
/// The speed that the bits in c_cflag name; `other` is the one given beside them (BOTHER).
fn speed(bits: u32, other: u32) -> u32 {
    const LOW: [u32; 16] = [0, 50, 75, 110, 134, 150, 200, 300, 600, 1200, 1800, 2400, 4800, 9600, 19200, 38400];
    const HIGH: [u32; 15] = [57600, 115200, 230400, 460800, 500000, 576000, 921600, 1000000, 1152000, 1500000, 2000000, 2500000, 3000000, 3500000, 4000000];
    let low = (bits & 15) as usize;
    if bits & BOTHER == 0 { LOW[low] } else { low.checked_sub(1).map_or(other, |k| HIGH[k]) }
}
impl Termios {
    pub fn bytes(&self) -> [u8; TERMIOS2] {
        let mut b = [0u8; TERMIOS2];
        for (k, w) in [self.iflag, self.oflag, self.cflag, self.lflag].into_iter().enumerate() {
            b[4 * k..4 * k + 4].copy_from_slice(&w.to_le_bytes());
        }
        b[16] = self.line;
        b[17..36].copy_from_slice(&self.cc);
        b[36..40].copy_from_slice(&self.ispeed.to_le_bytes());
        b[40..44].copy_from_slice(&self.ospeed.to_le_bytes());
        b
    }
    /// These modes with what a program gives (a termios, or a termios2) put
    /// in. A pty's bytes always have eight bits and no parity.
    fn with(&self, b: &[u8]) -> Option<Termios> {
        let word = |at: usize| b.get(at..at + 4).map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]]));
        let mut t = Termios { iflag: word(0)?, oflag: word(4)?, cflag: word(8)?, lflag: word(12)?, line: *b.get(16)?, ..*self };
        t.cc.copy_from_slice(b.get(17..TERMIOS)?);
        let (ispeed, ospeed) = (word(36).unwrap_or(self.ispeed), word(40).unwrap_or(self.ospeed));
        t.ospeed = speed(t.cflag & CBAUD, ospeed);
        t.ispeed = match t.cflag >> 16 & CBAUD {
            0 => t.ospeed,
            bits => speed(bits, ispeed),
        };
        t.cflag = t.cflag & !PARENB | CS8 | CREAD;
        Some(t)
    }
}

/// Which end of the pair a descriptor is. `Current` is the slave opened as /dev/tty.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum End {
    Master,
    Slave,
    Current,
}

/// Whom a signal is for: a process group, or a session's leader alone.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum To {
    Group(u32),
    Process(u32),
}
pub type Signal = (To, u32);

/// What a call comes to that a program behind makes on its terminal: another
/// group than its own is in front there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Behind {
    GoesOn,
    /// EIO: the program would not hear the signal, or nobody would ever let it go on.
    Refused,
    /// Its whole group gets the signal, and the call is made again after that.
    Signal,
}
/// Linux's rule (__tty_check_change). `signo`: SIGTTIN for a read, SIGTTOU for
/// a write with TOSTOP and for what `for_front` names. `deaf`: the caller
/// blocks or ignores it; `orphaned`: its group is (signal.rs).
pub fn behind(signo: u32, deaf: bool, orphaned: bool) -> Behind {
    match (deaf, orphaned) {
        (true, _) if signo == SIGTTOU => Behind::GoesOn,
        (false, false) => Behind::Signal,
        _ => Behind::Refused,
    }
}
/// Whether an ioctl changes the terminal for all its programs, so that one
/// behind gets SIGTTOU. (By the master too for its slave's modes and group in
/// front, should a program hold the master of its own terminal.)
pub fn for_front(request: u32, end: End) -> bool {
    match request {
        TCSETS | TCSETSW | TCSETSF | TCSETS2 | TCSETSW2 | TCSETSF2 | TIOCSPGRP => true,
        TCSBRK | TCSBRKP | TCXONC | TCFLSH => end != End::Master,
        _ => false,
    }
}

/// The process that asks. `apart`: it gave up its session's terminal (TIOCNOTTY).
#[derive(Clone, Copy, Debug)]
pub struct Caller {
    pub pid: u32,
    pub group: u32,
    pub session: u32,
    pub apart: bool,
}

/// Echo that is still to go through output processing (n_tty's echo buffer).
#[derive(Clone, Copy)]
enum Echo {
    Byte(u8),
    /// A control character shown as ^X.
    Control(u8),
    /// Go back over a tab: columns since the tab before it, with 0x80, or since the line began.
    Tab(u8),
    /// The line begins in this column.
    Begin,
    /// A byte that takes no column of its own was echoed.
    Back,
}

/// What erasing has to know of the line being typed. It is kept as the keys come:
/// a walk back over the line for each of them would hold up every app, as each
/// second key of a program that types can be one that erases.
#[derive(Default, PartialEq)]
struct Line {
    /// Characters that begin in it: none, and there is nothing to erase.
    chars: usize,
    /// Columns since its last tab, and what that was before each of its tabs
    /// (three bits of them are used).
    columns: u8,
    tabs: Vec<u8>,
}

pub struct Pair {
    pub number: u32,
    /// The process tree that made it, which alone sees it in /dev/pts.
    tree: u32,
    /// The account of its app (account.rs): the limit counts by that, for a
    /// process whose parent has ended is a tree of its own.
    app: u32,
    locked: bool,
    pub termios: Termios,
    size: [u8; 8],

    /// Typed and not read; with ICANON, the first `ready` bytes are whole lines.
    input: VecDeque<u8>,
    ready: usize,
    line: Line,
    /// Where lines end, counted from the first byte ever typed; `taken` of
    /// them are gone from `input`. An end that holds 0 is an end of file: it
    /// is not read itself.
    ends: VecDeque<u64>,
    taken: u64,
    /// Output that the master read.
    given: u64,
    /// Typed while `input` was full.
    pending: VecDeque<u8>,
    /// The next byte is text whatever it is (VLNEXT). `erasing`: inside ECHOPRT's \.../.
    literal: bool,
    erasing: bool,
    /// When something was typed last (ns): VTIME counts from there.
    typed: u64,

    output: VecDeque<u8>,
    echo: VecDeque<Echo>,
    column: u32,
    begin: u32,
    /// Output is stopped (^S, or TCOOFF: `held` until TCOON), and the master's own by TCOOFF.
    stopped: bool,
    held: bool,
    master_held: bool,

    /// Slave descriptors now, and whether there ever was one.
    slaves: u32,
    opened: bool,
    /// The master is closed.
    pub hung: bool,

    /// The session whose terminal it is and the group in front of it; 0: none.
    session: u32,
    group: u32,
    /// As it was when the master closed: the leader's end is still to be told to the group.
    left: Option<(u32, u32)>,

    signals: Vec<Signal>,
    changed: bool,
}
pub type PairRef = Rc<RefCell<Pair>>;

fn control(c: u8) -> bool {
    c < 32 || c == 127
}
/// Linux's isalnum, which knows Latin-1.
fn word(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c >= 0xc0 && c != 0xd7 && c != 0xf7
}

impl Pair {
    fn new(number: u32, tree: u32, app: u32) -> Pair {
        Pair {
            number,
            tree,
            app,
            locked: true,
            termios: Termios::default(),
            size: [0; 8],
            input: VecDeque::new(),
            ready: 0,
            line: Line::default(),
            ends: VecDeque::new(),
            taken: 0,
            given: 0,
            pending: VecDeque::new(),
            literal: false,
            erasing: false,
            typed: 0,
            output: VecDeque::new(),
            echo: VecDeque::new(),
            column: 0,
            begin: 0,
            stopped: false,
            held: false,
            master_held: false,
            slaves: 0,
            opened: false,
            hung: false,
            session: 0,
            group: 0,
            left: None,
            signals: Vec::new(),
            changed: false,
        }
    }
    fn local(&self, bits: u32) -> bool {
        self.termios.lflag & bits != 0
    }
    fn takes(&self, bits: u32) -> bool {
        self.termios.iflag & bits != 0
    }
    /// Is `c` the character in this place? (0 is none.)
    fn is(&self, c: u8, place: usize) -> bool {
        c != 0 && c == self.termios.cc[place]
    }
    /// A later byte of a UTF-8 character: no column of its own.
    fn later(&self, c: u8) -> bool {
        self.takes(IUTF8) && c & 0xc0 == 0x80
    }
    /// Programs behind may not write (TOSTOP).
    pub fn quiet_behind(&self) -> bool {
        self.local(TOSTOP)
    }
    pub fn signal(&mut self, to: To, signo: u32) {
        if !self.signals.contains(&(to, signo)) {
            self.signals.push((to, signo));
        }
    }
    fn signal_front(&mut self, signo: u32) {
        if self.group != 0 {
            self.signal(To::Group(self.group), signo);
        }
    }

    // ---- output: the program's bytes on their way to the master ----

    fn room(&self) -> usize {
        if self.stopped { 0 } else { OUT_CAP.saturating_sub(self.output.len()) }
    }
    /// One byte through output processing (OPOST): how much of `space` it took, None if it does not fit.
    fn show(&mut self, c: u8, space: usize) -> Option<usize> {
        if space == 0 {
            return None;
        }
        let on = |bit: u32| self.termios.oflag & bit != 0;
        let mut c = c;
        match c {
            b'\n' => {
                if on(ONLRET) {
                    self.column = 0;
                }
                if on(ONLCR) {
                    if space < 2 {
                        return None;
                    }
                    (self.column, self.begin) = (0, 0);
                    self.output.extend(b"\r\n");
                    return Some(2);
                }
                self.begin = self.column;
            }
            b'\r' => {
                if on(ONOCR) && self.column == 0 {
                    return Some(0);
                }
                if on(OCRNL) {
                    c = b'\n';
                }
                if c == b'\r' || on(ONLRET) {
                    (self.column, self.begin) = (0, 0);
                }
            }
            b'\t' => {
                let n = 8 - (self.column & 7);
                if self.termios.oflag & XTABS == XTABS {
                    if space < n as usize {
                        return None;
                    }
                    self.output.extend(&b"        "[..n as usize]);
                    self.column = self.column.wrapping_add(n);
                    return Some(n as usize);
                }
                self.column = self.column.wrapping_add(n);
            }
            8 => self.column = self.column.saturating_sub(1),
            c if !control(c) && !self.later(c) => self.column = self.column.wrapping_add(1),
            _ => {}
        }
        self.output.push_back(c);
        Some(1)
    }
    /// The program writes: how much was taken. `room` is what the writer may
    /// still keep in the runtime's heap. A byte goes whole, with all it
    /// becomes, or not at all; with `whole`, so does the write, unless
    /// nothing else is there to be read first.
    pub fn write(&mut self, data: &[u8], room: usize, whole: bool) -> usize {
        self.show_echo();
        let mut space = room.min(self.room());
        if self.output.try_reserve(space).is_err() {
            return 0;
        }
        let before = (self.output.len(), self.column, self.begin);
        let mut at = 0;
        if self.termios.oflag & OPOST == 0 {
            at = data.len().min(space);
            self.output.extend(&data[..at]);
        }
        while self.termios.oflag & OPOST != 0 && at < data.len() {
            // Text goes in one piece.
            let run = data[at..].iter().take(space).take_while(|&&c| !control(c)).count();
            if run > 0 {
                let text = &data[at..at + run];
                self.column = self.column.wrapping_add(text.iter().filter(|&&c| !self.later(c)).count() as u32);
                self.output.extend(text);
                (at, space) = (at + run, space - run);
                continue;
            }
            let Some(n) = self.show(data[at], space) else { break };
            (at, space) = (at + 1, space - n);
        }
        if whole && at < data.len() && before.0 > 0 {
            self.output.truncate(before.0);
            (self.column, self.begin) = (before.1, before.2);
            at = 0;
        }
        self.changed |= at > 0;
        at
    }
    /// What the master may read. None: nothing yet.
    pub fn read_master(&mut self, len: usize) -> Result<Vec<u8>, i32> {
        if len == 0 {
            return Ok(Vec::new());
        }
        if self.output.is_empty() {
            return Err(if self.orphaned() { EIO } else { EAGAIN });
        }
        let n = len.min(self.output.len());
        self.given += n as u64;
        let out = self.output.drain(..n).collect();
        self.show_echo();
        self.changed = true;
        Ok(out)
    }
    /// No program has the slave any more.
    fn orphaned(&self) -> bool {
        self.opened && self.slaves == 0
    }
    /// Bytes of the runtime's heap that the end's writers keep there.
    pub fn held_by(&self, end: End) -> usize {
        if end == End::Master { self.input.len() + self.pending.len() } else { self.output.len() }
    }
    fn stop(&mut self) {
        self.stopped = true;
    }
    fn start(&mut self) {
        if self.stopped && !self.held {
            self.stopped = false;
            self.show_echo();
        }
    }

    // ---- echo ----

    fn echo(&mut self, e: Echo) {
        if self.echo.len() < ECHO_CAP {
            self.echo.push_back(e);
        }
    }
    fn echo_raw(&mut self, text: &[u8]) {
        for &c in text {
            self.echo(Echo::Byte(c));
        }
    }
    fn echo_char(&mut self, c: u8) {
        let hat = self.local(ECHOCTL) && control(c) && c != b'\t';
        self.echo(if hat { Echo::Control(c) } else { Echo::Byte(c) });
    }
    /// The first character of a line marks where it began: a tab in it is erased from there.
    fn echo_begin(&mut self) {
        if self.ready == self.input.len() {
            self.echo(Echo::Begin);
        }
    }
    /// The end of what ECHOPRT shows as erased.
    fn erased(&mut self) {
        if self.erasing {
            self.erasing = false;
            self.echo_raw(b"/");
        }
    }
    /// Echo goes to the output as far as there is room.
    fn show_echo(&mut self) {
        while let Some(&e) = self.echo.front() {
            let space = self.room();
            let fits = match e {
                Echo::Byte(c) if self.termios.oflag & OPOST != 0 => self.show(c, space).is_some(),
                Echo::Byte(c) if space > 0 => {
                    self.output.push_back(c);
                    true
                }
                Echo::Control(c) if space > 1 => {
                    self.output.extend(&[b'^', c ^ 0x40]);
                    self.column = self.column.wrapping_add(2);
                    true
                }
                Echo::Tab(n) => {
                    let n = if n & 0x80 != 0 { u32::from(n) } else { self.begin.wrapping_add(u32::from(n)) };
                    let back = 8 - (n & 7);
                    if space >= back as usize {
                        self.output.extend(&[8u8; 8][..back as usize]);
                        self.column = self.column.saturating_sub(back);
                    }
                    space >= back as usize
                }
                Echo::Begin => {
                    self.begin = self.column;
                    true
                }
                Echo::Back => {
                    self.column = self.column.saturating_sub(1);
                    true
                }
                _ => false,
            };
            if !fits {
                break;
            }
            self.echo.pop_front();
            self.changed = true;
        }
    }

    // ---- input: what is typed at the master ----

    /// Nothing typed means anything special.
    fn raw(&self) -> bool {
        !self.takes(IGNCR | ICRNL | INLCR | IXON) && !self.local(ICANON | ISIG | ECHO)
    }
    /// The master writes: how much was taken.
    pub fn type_in(&mut self, data: &[u8], now: u64) -> usize {
        if self.master_held {
            return 0;
        }
        let data = &data[..data.len().min(SLICE)];
        let direct = if self.pending.is_empty() { self.receive(data) } else { 0 };
        let later = (data.len() - direct).min(PENDING - self.pending.len().min(PENDING));
        self.pending.extend(&data[direct..direct + later]);
        if direct + later > 0 {
            (self.typed, self.changed) = (now, true);
        }
        direct + later
    }
    /// Room for `len` bytes more at the master, whatever the program reads meanwhile.
    pub fn takes_whole(&self, len: usize) -> bool {
        !self.master_held && PENDING - self.pending.len().min(PENDING) >= len.min(PENDING)
    }
    /// What waited for room goes on.
    fn receive_pending(&mut self) {
        if self.pending.is_empty() {
            return;
        }
        let all: Vec<u8> = self.pending.drain(..).collect();
        let n = self.receive(&all);
        self.pending.extend(&all[n..]);
        self.changed = true;
    }
    fn receive(&mut self, data: &[u8]) -> usize {
        let mut at = 0;
        while at < data.len() {
            let have = self.input.len();
            if self.raw() && !self.literal {
                let n = (LINE - 1).saturating_sub(have).min(data.len() - at);
                if n == 0 {
                    break;
                }
                self.input.extend(&data[at..at + n]);
                at += n;
                continue;
            }
            if have >= LINE - 1 {
                // A line that is too long still ends and can be erased: each
                // new byte takes the last one's place.
                if !self.local(ICANON) || self.ready > 0 {
                    break;
                }
                if have >= LINE {
                    let last = self.input.pop_back();
                    self.shorter(last.unwrap_or(0));
                }
            }
            self.key(data[at]);
            at += 1;
            if self.echo.len() >= 256 {
                self.show_echo();
            }
        }
        self.show_echo();
        at
    }
    fn key(&mut self, c: u8) {
        if core::mem::take(&mut self.literal) {
            return self.text(c);
        }
        if self.takes(IXON) {
            if self.is(c, VSTART) {
                return self.start();
            }
            if self.is(c, VSTOP) {
                return self.stop();
            }
        }
        if self.local(ISIG) {
            for (place, signo) in [(VINTR, SIGINT), (VQUIT, SIGQUIT), (VSUSP, SIGTSTP)] {
                if self.is(c, place) {
                    return self.interrupt(c, signo);
                }
            }
        }
        if self.takes(IXON) && self.takes(IXANY) {
            self.start();
        }
        let typed = c;
        let mut c = c;
        if c == b'\r' && self.takes(IGNCR) {
            return;
        } else if c == b'\r' && self.takes(ICRNL) {
            c = b'\n';
        } else if c == b'\n' && self.takes(INLCR) {
            c = b'\r';
        }
        if self.local(ICANON) {
            return self.edit(c);
        }
        if self.local(ECHO) {
            self.erased();
            // A new line shows as one if it is a return's: a typed one is ^J here.
            if c == b'\n' && typed == b'\r' {
                self.echo_raw(b"\n");
            } else {
                self.echo_begin();
                self.echo_char(c);
            }
        }
        self.input.push_back(c);
    }
    /// Text of a line.
    fn text(&mut self, c: u8) {
        if self.local(ECHO) {
            self.erased();
            self.echo_begin();
            self.echo_char(c);
        }
        self.input.push_back(c);
        self.longer(c);
    }
    fn interrupt(&mut self, c: u8, signo: u32) {
        self.signal_front(signo);
        if !self.local(NOFLSH) {
            self.echo.clear();
            self.output.truncate(TAKEN);
            self.forget_input();
        }
        if self.takes(IXON) {
            self.start();
        }
        if self.local(ECHO) {
            self.echo_char(c);
        }
    }
    /// A byte with ICANON.
    fn edit(&mut self, c: u8) {
        let extended = self.local(IEXTEN);
        if self.is(c, VERASE) || self.is(c, VKILL) || self.is(c, VWERASE) && extended {
            return self.erase(c);
        }
        if self.is(c, VLNEXT) && extended {
            self.literal = true;
            if self.local(ECHO) {
                self.erased();
                if self.local(ECHOCTL) {
                    self.echo_raw(b"^\x08");
                }
            }
            return;
        }
        if self.is(c, VREPRINT) && extended && self.local(ECHO) {
            self.erased();
            self.echo_char(c);
            self.echo_raw(b"\n");
            for k in self.ready..self.input.len() {
                if self.echo.len() >= ECHO_CAP {
                    self.show_echo();
                    if self.echo.len() >= ECHO_CAP {
                        break;
                    }
                }
                self.echo_char(self.input[k]);
            }
            return;
        }
        if c == b'\n' {
            if self.local(ECHO | ECHONL) {
                self.echo_raw(b"\n");
            }
            return self.end_line(c);
        }
        if self.is(c, VEOF) {
            return self.end_line(0);
        }
        if self.is(c, VEOL) || self.is(c, VEOL2) && extended {
            if self.local(ECHO) {
                self.echo_begin();
                self.echo_char(c);
            }
            return self.end_line(c);
        }
        self.text(c);
    }
    fn end_line(&mut self, c: u8) {
        self.ends.push_back(self.taken + self.input.len() as u64);
        self.input.push_back(c);
        self.new_line();
    }
    /// All that is there is whole lines.
    fn new_line(&mut self) {
        self.ready = self.input.len();
        self.line = Line::default();
    }
    /// Columns of a character that is no tab.
    fn width(&self, c: u8) -> u8 {
        match c {
            c if control(c) => if self.local(ECHOCTL) { 2 } else { 0 },
            c => u8::from(!self.later(c)),
        }
    }
    /// `c` came to the line being typed.
    fn longer(&mut self, c: u8) {
        self.line.chars += usize::from(!self.later(c));
        if c == b'\t' {
            self.line.tabs.push(core::mem::take(&mut self.line.columns));
        } else {
            self.line.columns = self.line.columns.wrapping_add(self.width(c));
        }
    }
    /// `c`, its last one, went.
    fn shorter(&mut self, c: u8) {
        self.line.chars = self.line.chars.saturating_sub(usize::from(!self.later(c)));
        if c == b'\t' {
            self.line.columns = self.line.tabs.pop().unwrap_or(0);
        } else {
            self.line.columns = self.line.columns.wrapping_sub(self.width(c));
        }
    }
    fn measure(&mut self) {
        self.line = Line::default();
        for k in self.ready..self.input.len() {
            self.longer(self.input[k]);
        }
    }
    #[cfg(test)]
    pub fn measured(&mut self) -> bool {
        let was = core::mem::take(&mut self.line);
        self.measure();
        !self.local(ICANON) || was == self.line
    }
    /// VERASE, VWERASE and VKILL on the line being typed.
    fn erase(&mut self, key: u8) {
        if self.ready >= self.input.len() {
            return;
        }
        let one = self.is(key, VERASE);
        let kill = !one && !self.is(key, VWERASE);
        if kill && !self.local(ECHO) {
            self.input.truncate(self.ready);
            return self.new_line();
        }
        if kill && !(self.local(ECHOK) && self.local(ECHOKE) && self.local(ECHOE)) {
            self.input.truncate(self.ready);
            self.new_line();
            self.erased();
            self.echo_char(self.termios.cc[VKILL]);
            if self.local(ECHOK) {
                self.echo_raw(b"\n");
            }
            return;
        }
        let mut seen = false;
        while self.line.chars > 0 {
            // One character, of several bytes perhaps, and never half of it.
            let mut at = self.input.len() - 1;
            while self.later(self.input[at]) && at > self.ready {
                at -= 1;
            }
            let c = self.input[at];
            if !one && !kill {
                if word(c) {
                    seen = true;
                } else if seen {
                    break;
                }
            }
            let rest: Vec<u8> = self.input.drain(at..).skip(1).collect();
            self.shorter(c);
            if self.local(ECHO) {
                if self.local(ECHOPRT) {
                    if !self.erasing {
                        self.echo_raw(b"\\");
                        self.erasing = true;
                    }
                    self.echo_char(c);
                    for b in rest {
                        self.echo(Echo::Byte(b));
                        self.echo(Echo::Back);
                    }
                } else if one && !self.local(ECHOE) {
                    self.echo_char(self.termios.cc[VERASE]);
                } else if c == b'\t' {
                    let after = !self.line.tabs.is_empty();
                    self.echo(Echo::Tab(self.line.columns & 7 | if after { 0x80 } else { 0 }));
                } else {
                    if control(c) && self.local(ECHOCTL) {
                        self.echo_raw(b"\x08 \x08");
                    }
                    if !control(c) || self.local(ECHOCTL) {
                        self.echo_raw(b"\x08 \x08");
                    }
                }
            }
            if one {
                break;
            }
        }
        if self.input.len() == self.ready && self.local(ECHO) {
            self.erased();
        }
    }
    fn forget_input(&mut self) {
        self.taken += self.input.len() as u64;
        self.input.clear();
        self.ends.clear();
        self.new_line();
        self.erasing = false;
    }

    // ---- input: the program reads ----

    /// Is there enough for a read? For poll, with VMIN alone, only that many bytes count.
    fn readable(&self, poll: bool) -> bool {
        if self.local(ICANON) {
            return self.ready > 0;
        }
        let (min, time) = (self.termios.cc[VMIN], self.termios.cc[VTIME]);
        let need = if poll && time == 0 { min.max(1) } else { 1 };
        self.input.len() >= usize::from(need)
    }
    /// A read of the slave. `now`: it does not wait (any longer), for a
    /// non-blocking descriptor or because its time (VTIME) is over.
    /// EAGAIN: it has to.
    pub fn read(&mut self, len: usize, now: Option<Over>) -> Result<Vec<u8>, i32> {
        if self.hung || len == 0 {
            return Ok(Vec::new());
        }
        if self.local(ICANON) {
            if self.ready == 0 {
                return Err(EAGAIN);
            }
            let out = self.take_line(len);
            self.receive_pending();
            self.changed = true;
            return Ok(out);
        }
        let (min, time) = (usize::from(self.termios.cc[VMIN]), self.termios.cc[VTIME]);
        if self.input.is_empty() {
            let nothing = min == 0 && (time == 0 || now == Some(Over::Time));
            return if nothing { Ok(Vec::new()) } else { Err(EAGAIN) };
        }
        if self.input.len() < min.min(len) && now.is_none() {
            return Err(EAGAIN);
        }
        let n = len.min(self.input.len());
        self.taken += n as u64;
        let out = self.input.drain(..n).collect();
        self.receive_pending();
        self.changed = true;
        Ok(out)
    }
    fn take_line(&mut self, len: usize) -> Vec<u8> {
        let end = self.ends.front().map(|e| (e - self.taken) as usize).filter(|&e| e < len.min(self.ready));
        let (n, gone) = match end {
            // An end of file is taken and not given.
            Some(e) if self.input[e] == 0 => (e, e + 1),
            Some(e) => (e + 1, e + 1),
            None => (len.min(self.ready), len.min(self.ready)),
        };
        let mut out: Vec<u8> = self.input.drain(..gone).collect();
        out.truncate(n);
        self.taken += gone as u64;
        self.ready -= gone;
        if end.is_some() {
            self.ends.pop_front();
        } else if self.ready > 0 && self.ends.front() == Some(&self.taken) && self.input[0] == 0 {
            // The read ends where the file does: the next one is not to find an empty line there.
            self.ends.pop_front();
            self.input.pop_front();
            self.taken += 1;
            self.ready -= 1;
        }
        out
    }
    /// When a read that waits is over by VTIME: from its beginning with
    /// VMIN 0, else from the last byte. `was` is what was said before.
    pub fn deadline(&self, now: u64, was: Option<u64>) -> Option<u64> {
        let (min, time) = (self.termios.cc[VMIN], self.termios.cc[VTIME]);
        let time = u64::from(time) * 100_000_000;
        if self.local(ICANON) || time == 0 {
            return None;
        }
        match was {
            Some(was) if min == 0 => Some(was),
            None if min == 0 => Some(now + time),
            _ if self.input.is_empty() => None,
            Some(was) => Some(was.max(self.typed + time)),
            None => Some(now + time),
        }
    }
    fn waiting(&self) -> usize {
        if !self.local(ICANON) {
            return self.input.len();
        }
        let hidden = self.ends.iter().filter(|&&e| self.input.get((e - self.taken) as usize) == Some(&0)).count();
        self.ready.saturating_sub(hidden)
    }

    // ---- poll ----

    /// What ever came for an end to read, for epoll (epoll.rs `Look`).
    pub fn came(&self, end: End) -> u64 {
        match end {
            End::Master => self.given + self.output.len() as u64,
            _ if self.local(ICANON) => self.taken + self.ready as u64,
            _ => self.taken + self.input.len() as u64,
        }
    }

    /// poll(2)'s bits. `room`: what a writer of the slave may still keep in the heap.
    pub fn poll(&self, end: End, room: usize) -> u32 {
        const IN: u32 = 1;
        const OUT: u32 = 4;
        const ERR: u32 = 8;
        const HUP: u32 = 0x10;
        let bit = |on: bool, bit: u32| if on { bit } else { 0 };
        if end == End::Master {
            return bit(!self.output.is_empty(), IN) | bit(!self.master_held && self.pending.len() < PENDING, OUT) | bit(self.orphaned(), HUP);
        }
        if self.hung {
            return IN | OUT | ERR | HUP;
        }
        bit(self.readable(true), IN) | bit(self.room().min(room) >= ONE, OUT)
    }

    // ---- modes ----

    fn set_termios(&mut self, t: Termios) {
        let old = core::mem::replace(&mut self.termios, t);
        if (old.lflag ^ t.lflag) & ICANON != 0 {
            // What is there stays and can be read, as one line of it.
            self.ends.clear();
            self.ready = 0;
            if self.local(ICANON) && !self.input.is_empty() {
                self.ready = self.input.len();
                self.ends.push_back(self.taken + self.ready as u64 - 1);
            }
            (self.erasing, self.literal) = (false, false);
        }
        // (ECHOCTL and IUTF8 say how wide a character is.)
        self.measure();
        if old.iflag & IXON != 0 && !self.takes(IXON) {
            self.start();
        }
        self.receive_pending();
        self.changed = true;
    }
    fn flush(&mut self, end: End, input: bool, output: bool) {
        // Each end's input is the other's output.
        let (typed, shown) = if end == End::Master { (output, input) } else { (input, output) };
        if typed {
            self.pending.clear();
            if end != End::Master {
                self.forget_input();
            }
        }
        if shown {
            self.output.truncate(if end == End::Master { 0 } else { TAKEN });
            self.show_echo();
        }
        self.changed = true;
    }

    // ---- opening, closing ----

    /// A descriptor of this end is closed (device.rs, OpenFile's Drop).
    pub fn close(&mut self, end: End) {
        self.changed = true;
        if end != End::Master {
            self.slaves = self.slaves.saturating_sub(1);
            return;
        }
        self.hung = true;
        self.forget_input();
        self.pending.clear();
        self.output.clear();
        self.echo.clear();
        if self.session != 0 {
            self.signal(To::Process(self.session), SIGHUP);
            self.signal(To::Process(self.session), SIGCONT);
            self.left = Some((self.session, self.group));
            (self.session, self.group) = (0, 0);
        }
    }
}

/// Why a read does not wait.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Over {
    NonBlocking,
    Time,
}

/// What an ioctl answers.
#[derive(Debug, PartialEq, Eq)]
pub enum Answer {
    Value(i32),
    /// To write where the argument points.
    Bytes(Vec<u8>),
    /// TIOCGPTPEER: open the slave with these flags.
    Peer(u32),
    /// TIOCNOTTY of a process that does not lead its session: it alone has no terminal now.
    Apart,
}
use Answer::Value;

const TCGETS: u32 = 0x5401;
const TCSETS: u32 = 0x5402;
const TCSETSW: u32 = 0x5403;
const TCSETSF: u32 = 0x5404;
const TCSBRK: u32 = 0x5409;
const TCXONC: u32 = 0x540a;
const TCFLSH: u32 = 0x540b;
const TIOCEXCL: u32 = 0x540c;
const TIOCNXCL: u32 = 0x540d;
const TIOCSCTTY: u32 = 0x540e;
const TIOCGPGRP: u32 = 0x540f;
const TIOCSPGRP: u32 = 0x5410;
const TIOCOUTQ: u32 = 0x5411;
const TIOCSTI: u32 = 0x5412;
const TIOCGWINSZ: u32 = 0x5413;
const TIOCSWINSZ: u32 = 0x5414;
const FIONREAD: u32 = 0x541b;
const TIOCNOTTY: u32 = 0x5422;
const TIOCGETD: u32 = 0x5424;
const TCSBRKP: u32 = 0x5425;
const TIOCGSID: u32 = 0x5429;
const TCGETS2: u32 = 0x802c_542a;
const TCSETS2: u32 = 0x402c_542b;
const TCSETSW2: u32 = 0x402c_542c;
const TCSETSF2: u32 = 0x402c_542d;
const TIOCGPTN: u32 = 0x8004_5430;
const TIOCSPTLCK: u32 = 0x4004_5431;
const TIOCSIG: u32 = 0x4004_5436;
const TIOCGPTLCK: u32 = 0x8004_5439;
const TIOCGPTPEER: u32 = 0x5441;

/// How many bytes a request reads where its argument points.
pub fn reads(request: u32) -> usize {
    match request {
        TCSETS | TCSETSW | TCSETSF => TERMIOS,
        TCSETS2 | TCSETSW2 | TCSETSF2 => TERMIOS2,
        TIOCSWINSZ => 8,
        TIOCSPGRP | TIOCSPTLCK => 4,
        _ => 0,
    }
}

/// Every pair, by its number.
#[derive(Default)]
pub struct Ptys {
    pairs: Vec<Option<PairRef>>,
    /// Sessions whose terminal hung up, with the group that was in front of
    /// it: that one hears of it when the session's leader ends.
    left: Vec<(u32, u32)>,
}

impl Ptys {
    pub fn pairs(&self) -> impl Iterator<Item = &PairRef> {
        self.pairs.iter().flatten()
    }
    /// Open /dev/ptmx: a new pair, locked, with the lowest free number.
    pub fn make(&mut self, tree: u32, app: u32) -> Result<PairRef, i32> {
        // (One that is closed at both ends and has nothing to tell is free before `settle` sees it.)
        for slot in self.pairs.iter_mut() {
            slot.take_if(|p| {
                let p = p.borrow();
                p.hung && p.slaves == 0 && p.signals.is_empty() && p.left.is_none()
            });
        }
        let held = self.pairs.iter().flatten().filter(|p| p.borrow().app == app).count();
        let n = self.pairs.iter().position(|p| p.is_none()).unwrap_or(self.pairs.len());
        if n >= MAX_PAIRS || held >= MAX_OF_APP {
            return Err(ENOSPC);
        }
        let pair = Rc::new(RefCell::new(Pair::new(n as u32, tree, app)));
        if n == self.pairs.len() {
            self.pairs.push(None);
        }
        self.pairs[n] = Some(pair.clone());
        Ok(pair)
    }
    /// Pair `number` as the caller, in process tree `tree`, sees it in
    /// /dev/pts: its own tree's, and its own terminal wherever it stands.
    pub fn seen(&self, number: usize, tree: u32, me: &Caller) -> Option<PairRef> {
        let pair = self.pairs.get(number)?.as_ref()?;
        let p = pair.borrow();
        (!p.hung && (p.tree == tree || p.session != 0 && p.session == me.session)).then(|| pair.clone())
    }
    pub fn list(&self, tree: u32, me: &Caller) -> Vec<u32> {
        (0..self.pairs.len()).filter(|&n| self.seen(n, tree, me).is_some()).map(|n| n as u32).collect()
    }
    /// The caller's controlling terminal.
    pub fn terminal(&self, me: &Caller) -> Option<PairRef> {
        if me.apart || me.session == 0 {
            return None;
        }
        self.pairs.iter().flatten().find(|p| p.borrow().session == me.session).cloned()
    }
    /// Whether `pair` is the caller's terminal and another group is in front there.
    pub fn is_behind(&self, pair: &PairRef, me: &Caller) -> bool {
        let front = pair.borrow().group;
        front != 0 && front != me.group && self.terminal(me).is_some_and(|t| Rc::ptr_eq(&t, pair))
    }
    /// tty_nr and tpgid of /proc/PID/stat.
    pub fn stat(&self, me: &Caller) -> (u32, i32) {
        self.terminal(me).map_or((0, -1), |p| (device(p.borrow().number), p.borrow().group as i32))
    }
    /// Open the slave. The caller counts as one until `close`. A session's
    /// leader without a terminal gets this one, if it may read it.
    pub fn open(&mut self, pair: &PairRef, me: &Caller, flags: u32) -> Result<(), i32> {
        {
            let mut p = pair.borrow_mut();
            if p.locked || p.hung {
                return Err(EIO);
            }
            p.slaves += 1;
            (p.opened, p.changed) = (true, true);
        }
        if flags & O_NOCTTY == 0 && flags & O_ACCMODE != O_WRONLY && me.pid == me.session && pair.borrow().session == 0 && self.terminal(me).is_none() {
            self.give(pair, me);
        }
        Ok(())
    }
    fn give(&mut self, pair: &PairRef, me: &Caller) {
        let mut p = pair.borrow_mut();
        (p.session, p.group) = (me.session, me.group);
        self.left.retain(|l| l.0 != me.session);
    }
    /// Process `pid` ended. If it led a session, its terminal is nobody's and the group in front hears of it.
    pub fn ended(&mut self, pid: u32) {
        if pid == 0 {
            return;
        }
        for p in self.pairs.iter().flatten() {
            let mut p = p.borrow_mut();
            if p.session == pid {
                p.signal_front(SIGHUP);
                (p.session, p.group) = (0, 0);
            }
            // (The master and the leader ended before `settle`.)
            if let Some((_, group)) = p.left.take_if(|l| l.0 == pid) {
                p.tell_left(group);
            }
        }
        while let Some(k) = self.left.iter().position(|l| l.0 == pid) {
            let (_, group) = self.left.swap_remove(k);
            // (No pair is left to carry it, perhaps: `settle` takes it from here.)
            self.left.push((0, group));
        }
    }
    /// What happened since the last look: the pairs that changed (their
    /// waits are to be looked at again), and the signals to send. Pairs
    /// nobody holds any more go.
    pub fn settle(&mut self) -> (Vec<PairRef>, Vec<Signal>) {
        let (mut changed, mut signals) = (Vec::new(), Vec::new());
        for slot in self.pairs.iter_mut() {
            let Some(pair) = slot else { continue };
            let mut p = pair.borrow_mut();
            signals.append(&mut p.signals);
            if let Some(l) = p.left.take().filter(|l| l.1 != 0) {
                self.left.push(l);
            }
            if core::mem::take(&mut p.changed) {
                changed.push(pair.clone());
            }
            if p.hung && p.slaves == 0 {
                drop(p);
                *slot = None;
            }
        }
        while self.pairs.last().is_some_and(|p| p.is_none()) {
            self.pairs.pop();
        }
        self.left.retain(|&(session, group)| {
            if session == 0 {
                signals.extend([(To::Group(group), SIGHUP), (To::Group(group), SIGCONT)]);
            }
            session != 0
        });
        (changed, signals)
    }
    /// No pair, and nobody left to tell: nothing to settle.
    pub fn idle(&self) -> bool {
        self.pairs.is_empty() && self.left.is_empty()
    }
    /// Something is to be settled now: the serve loop must not sleep.
    pub fn unsettled(&self) -> bool {
        let new = |p: &PairRef| {
            let p = p.borrow();
            p.changed || !p.signals.is_empty()
        };
        self.left.iter().any(|l| l.0 == 0) || self.pairs.iter().flatten().any(new)
    }

    /// An ioctl on a descriptor of `pair`. `arg` is the argument as a word;
    /// `data` the bytes it points to (`reads` of them; None if the caller
    /// cannot read them); `may_read`: the descriptor was opened for reading;
    /// `session_of`: the session of a process group, None if there is none.
    #[allow(clippy::too_many_arguments)]
    pub fn ioctl(
        &mut self, pair: &PairRef, end: End, me: &Caller, may_read: bool, request: u32, arg: u32, data: Option<&[u8]>,
        session_of: &dyn Fn(u32) -> Option<u32>,
    ) -> Answer {
        let master = end == End::Master;
        let word = || data.and_then(|d| d.get(..4)).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        let int = |v: u32| Answer::Bytes(v.to_le_bytes().to_vec());
        // Its own terminal: the only one a program may ask about by the slave.
        let own = self.terminal(me).is_some_and(|t| Rc::ptr_eq(&t, pair));
        if request == TIOCSCTTY {
            return Value(self.take(pair, me, may_read));
        }
        let mut p = pair.borrow_mut();
        if p.hung {
            return Value(if request == TIOCSPGRP { ENOTTY } else { EIO });
        }
        match request {
            TCGETS => Answer::Bytes(p.termios.bytes()[..TERMIOS].to_vec()),
            TCGETS2 => Answer::Bytes(p.termios.bytes().to_vec()),
            TCSETS | TCSETSW | TCSETSF | TCSETS2 | TCSETSW2 | TCSETSF2 => {
                let Some(t) = data.and_then(|d| p.termios.with(d)) else { return Value(EFAULT) };
                if matches!(request, TCSETSF | TCSETSF2) {
                    p.forget_input();
                }
                p.set_termios(t);
                Value(0)
            }
            TIOCGWINSZ => Answer::Bytes(p.size.to_vec()),
            TIOCSWINSZ => {
                let Some(size) = data.and_then(|d| d.try_into().ok()) else { return Value(EFAULT) };
                if p.size != size {
                    p.size = size;
                    p.signal_front(SIGWINCH);
                }
                Value(0)
            }
            FIONREAD if master => int(p.output.len().min(TAKEN) as u32),
            FIONREAD => int(p.waiting() as u32),
            // (Linux says so too: what was written is with the other end at once.)
            TIOCOUTQ | TIOCGETD => int(0),
            TCSBRK | TCSBRKP | TIOCEXCL | TIOCNXCL => Value(0),
            TCXONC => {
                match (arg, master) {
                    (0, true) => p.master_held = true,
                    (1, true) => p.master_held = false,
                    (0, false) => {
                        p.held = true;
                        p.stop();
                    }
                    (1, false) => {
                        if core::mem::take(&mut p.held) {
                            p.start();
                        }
                    }
                    (2 | 3, _) => {
                        let place = if arg == 2 { VSTOP } else { VSTART };
                        let c = if master { Termios::default().cc[place] } else { p.termios.cc[place] };
                        if master {
                            if p.pending.len() < PENDING {
                                p.pending.push_back(c);
                            }
                            p.receive_pending();
                        } else if c != 0 && p.output.len() < OUT_CAP {
                            p.output.push_back(c);
                        }
                    }
                    _ => return Value(EINVAL),
                }
                p.changed = true;
                Value(0)
            }
            TCFLSH if arg <= 2 => {
                p.flush(end, arg != 1, arg != 0);
                Value(0)
            }
            TCFLSH => Value(EINVAL),
            TIOCSTI => Value(EIO),
            TIOCNOTTY if !own || master => Value(ENOTTY),
            TIOCNOTTY if me.pid != me.session => Answer::Apart,
            TIOCNOTTY => {
                p.signal_front(SIGHUP);
                p.signal_front(SIGCONT);
                (p.session, p.group) = (0, 0);
                Value(0)
            }
            TIOCGPGRP if master || own => int(p.group),
            TIOCGSID if p.session != 0 && (master || own) => int(p.session),
            TIOCSPGRP if own => {
                let Some(group) = word() else { return Value(EFAULT) };
                if group as i32 <= 0 {
                    return Value(if group == 0 { ESRCH } else { EINVAL });
                }
                match session_of(group) {
                    None => Value(ESRCH),
                    Some(s) if s != me.session => Value(EPERM),
                    Some(_) => {
                        p.group = group;
                        Value(0)
                    }
                }
            }
            TIOCGPGRP | TIOCGSID | TIOCSPGRP => Value(ENOTTY),
            TIOCGPTPEER => if master { Answer::Peer(arg) } else { Value(EIO) },
            TIOCGPTN if master => int(p.number),
            TIOCGPTLCK if master => int(p.locked as u32),
            TIOCSPTLCK if master => match word() {
                Some(on) => {
                    p.locked = on != 0;
                    Value(0)
                }
                None => Value(EFAULT),
            },
            TIOCSIG if master => {
                if !matches!(arg, SIGINT | SIGQUIT | SIGTSTP) {
                    return Value(EINVAL);
                }
                p.signal_front(arg);
                Value(0)
            }
            _ => Value(ENOTTY),
        }
    }
    /// TIOCSCTTY: a session's leader without a terminal takes one that is nobody's.
    fn take(&mut self, pair: &PairRef, me: &Caller, may_read: bool) -> i32 {
        let (hung, session) = (pair.borrow().hung, pair.borrow().session);
        if hung {
            return EIO;
        }
        if me.pid != me.session || me.apart {
            return EPERM;
        }
        if session == me.session {
            return 0;
        }
        if session != 0 || !may_read || self.terminal(me).is_some() {
            return EPERM;
        }
        self.give(pair, me);
        0
    }
}
impl Pair {
    fn tell_left(&mut self, group: u32) {
        if group != 0 {
            self.signal(To::Group(group), SIGHUP);
            self.signal(To::Group(group), SIGCONT);
        }
    }
}

/// A slave's device number, as stat and /proc/PID/stat have it.
pub const fn device(number: u32) -> u32 {
    136 << 8 | number & 0xff | (number & !0xff) << 12
}
