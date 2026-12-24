//! Host tests for pseudo-terminals (runtime/open/pty.rs): the line
//! discipline, the modes, the ioctls, the controlling terminal and what a
//! hangup does. Run by `make test-unit`:
//!     rustc --edition=2021 --test -O runtime/open/tests/pty_host.rs -o build/tests/abi/pty
//!
//! What is expected of typed keys (TYPED) and of written text (WRITTEN) is
//! what real Linux (7.2) answered to the same bytes.
#![allow(dead_code)]
extern crate alloc;

#[path = "../pty.rs"]
mod pty;

use pty::*;

const EPERM: i32 = -1;
const ESRCH: i32 = -3;
const EIO: i32 = -5;
const EAGAIN: i32 = -11;
const EFAULT: i32 = -14;
const EINVAL: i32 = -22;
const ENOTTY: i32 = -25;
const ENOSPC: i32 = -28;

const IGNCR: u32 = 0x80;
const ICRNL: u32 = 0x100;
const INLCR: u32 = 0x40;
const IXON: u32 = 0x400;
const IXANY: u32 = 0x800;
const IUTF8: u32 = 0x4000;
const OPOST: u32 = 1;
const ONLCR: u32 = 4;
const OCRNL: u32 = 8;
const ONOCR: u32 = 0x10;
const ONLRET: u32 = 0x20;
const XTABS: u32 = 0x1800;
const ISIG: u32 = 1;
const ICANON: u32 = 2;
const ECHO: u32 = 8;
const ECHOE: u32 = 0x10;
const ECHOK: u32 = 0x20;
const ECHONL: u32 = 0x40;
const NOFLSH: u32 = 0x80;
const TOSTOP: u32 = 0x100;
const ECHOCTL: u32 = 0x200;
const ECHOPRT: u32 = 0x400;
const ECHOKE: u32 = 0x800;
const IEXTEN: u32 = 0x8000;
const VTIME: usize = 5;
const VMIN: usize = 6;

const TCGETS: u32 = 0x5401;
const TCSETS: u32 = 0x5402;
const TCSETSF: u32 = 0x5404;
const TCSBRK: u32 = 0x5409;
const TCXONC: u32 = 0x540a;
const TCFLSH: u32 = 0x540b;
const TIOCSCTTY: u32 = 0x540e;
const TIOCGPGRP: u32 = 0x540f;
const TIOCSPGRP: u32 = 0x5410;
const TIOCSTI: u32 = 0x5412;
const TIOCGWINSZ: u32 = 0x5413;
const TIOCSWINSZ: u32 = 0x5414;
const FIONREAD: u32 = 0x541b;
const TIOCNOTTY: u32 = 0x5422;
const TIOCGSID: u32 = 0x5429;
const TCGETS2: u32 = 0x802c_542a;
const TCSETS2: u32 = 0x402c_542b;
const TIOCGPTN: u32 = 0x8004_5430;
const TIOCSPTLCK: u32 = 0x4004_5431;
const TIOCSIG: u32 = 0x4004_5436;
const TIOCGPTLCK: u32 = 0x8004_5439;
const TIOCGPTPEER: u32 = 0x5441;

const O_RDWR: u32 = 2;
const O_WRONLY: u32 = 1;
const O_NOCTTY: u32 = 0o400;
const TREE: u32 = 100;
/// Room enough for any write here.
const ROOM: usize = 1 << 20;

fn leader(pid: u32) -> Caller {
    Caller { pid, group: pid, session: pid, apart: false }
}
fn member(pid: u32, group: u32, session: u32) -> Caller {
    Caller { pid, group, session, apart: false }
}

/// A pair with its slave open, as `ioctl` sees it.
struct Rig {
    all: Ptys,
    pair: PairRef,
    /// (group, session) of the groups there are.
    groups: Vec<(u32, u32)>,
}
fn rig() -> Rig {
    let mut all = Ptys::default();
    let pair = all.make(TREE, 1).unwrap();
    let mut r = Rig { all, pair, groups: Vec::new() };
    let me = leader(TREE);
    assert_eq!(r.master(&me, TIOCSPTLCK, 0, &0u32.to_le_bytes()), Answer::Value(0));
    let pair = r.pair.clone();
    r.all.open(&pair, &me, O_RDWR | O_NOCTTY).unwrap();
    r
}
impl Rig {
    fn ioctl(&mut self, end: End, me: &Caller, request: u32, arg: u32, data: &[u8]) -> Answer {
        let (pair, groups) = (self.pair.clone(), self.groups.clone());
        let n = reads(request);
        let data = (data.len() >= n).then(|| &data[..n]);
        self.all.ioctl(&pair, end, me, true, request, arg, data, &|g| groups.iter().find(|x| x.0 == g).map(|x| x.1))
    }
    fn master(&mut self, me: &Caller, request: u32, arg: u32, data: &[u8]) -> Answer {
        self.ioctl(End::Master, me, request, arg, data)
    }
    fn slave(&mut self, me: &Caller, request: u32, arg: u32, data: &[u8]) -> Answer {
        self.ioctl(End::Slave, me, request, arg, data)
    }
    /// Change the modes as tcsetattr does.
    fn modes(&mut self, f: impl FnOnce(&mut Termios)) {
        let mut t = self.pair.borrow().termios;
        f(&mut t);
        assert_eq!(self.slave(&leader(TREE), TCSETS, 0, &t.bytes()[..36]), Answer::Value(0));
    }
    fn raw(&mut self, min: u8, time: u8) {
        self.modes(|t| {
            t.iflag &= !(ICRNL | IXON);
            t.lflag &= !(ISIG | ICANON | ECHO | IEXTEN);
            (t.cc[VMIN], t.cc[VTIME]) = (min, time);
        });
    }
    /// Type, and what comes back.
    fn keys(&mut self, text: &[u8]) -> Vec<u8> {
        assert_eq!(self.pair.borrow_mut().type_in(text, 0), text.len());
        self.shown()
    }
    fn shown(&mut self) -> Vec<u8> {
        self.pair.borrow_mut().read_master(1 << 20).unwrap_or_default()
    }
    fn read(&mut self, len: usize) -> Result<Vec<u8>, i32> {
        self.pair.borrow_mut().read(len, Some(Over::NonBlocking))
    }
    fn print(&mut self, text: &[u8]) -> usize {
        self.pair.borrow_mut().write(text, ROOM, false)
    }
    fn mask(&self, end: End) -> u32 {
        self.pair.borrow().poll(end, ROOM)
    }
    fn waiting(&mut self) -> u32 {
        number(self.slave(&leader(TREE), FIONREAD, 0, &[]))
    }
    fn signals(&mut self) -> Vec<Signal> {
        self.all.settle().1
    }
}
fn number(a: Answer) -> u32 {
    match a {
        Answer::Bytes(b) => u32::from_le_bytes(b[..4].try_into().unwrap()),
        a => panic!("{a:?}"),
    }
}
fn text(b: &[u8]) -> String {
    b.escape_ascii().to_string()
}

/// One key press: what is typed, its echo, and FIONREAD after it.
type Key<'a> = (&'a [u8], &'a [u8], u32);
/// The case; c_iflag and c_lflag bits cleared and set; the size of the
/// program's reads; the keys; what those reads give.
type Typed<'a> = (&'a str, [u32; 4], usize, &'a [Key<'a>], &'a [&'a [u8]]);
#[rustfmt::skip]
const TYPED: &[Typed] = &[
    ("a line", [0, 0, 0, 0], 100, &[(b"hello", b"hello", 0), (b" you\r", b" you\r\n", 10)], &[b"hello you\n"]),
    ("two lines", [0, 0, 0, 0], 100, &[(b"one\ntwo\nthr", b"one\r\ntwo\r\nthr", 8), (b"ee\n", b"ee\r\n", 14)], &[b"one\n", b"two\n", b"three\n"]),
    ("a line in pieces", [0, 0, 0, 0], 3, &[(b"abcdef\n", b"abcdef\r\n", 7)], &[b"abc", b"def", b"\n"]),
    ("a line that fits", [0, 0, 0, 0], 4, &[(b"abc\nde\n", b"abc\r\nde\r\n", 7)], &[b"abc\n", b"de\n"]),
    ("erase", [0, 0, 0, 0], 100, &[(b"abc", b"abc", 0), (b"\x7f", b"\x08 \x08", 0), (b"\x7f\x7f", b"\x08 \x08\x08 \x08", 0), (b"\x7f", b"", 0), (b"x\n", b"x\r\n", 2)], &[b"x\n"]),
    ("erase in one write", [0, 0, 0, 0], 100, &[(b"abc\x7f\x7fd\n", b"abc\x08 \x08\x08 \x08d\r\n", 3)], &[b"ad\n"]),
    ("erase a control character", [0, 0, 0, 0], 100, &[(b"a\x01", b"a^A", 0), (b"\x7f", b"\x08 \x08\x08 \x08", 0), (b"\n", b"\r\n", 2)], &[b"a\n"]),
    ("erase a tab", [0, 0, 0, 0], 100, &[(b"a\t", b"a\t", 0), (b"\x7f", b"\x08\x08\x08\x08\x08\x08\x08", 0), (b"\x7f", b"\x08 \x08", 0), (b"\n", b"\r\n", 1)], &[b"\n"]),
    ("erase the second tab", [0, 0, 0, 0], 100, &[(b"a\tbc\t", b"a\tbc\t", 0), (b"\x7f", b"\x08\x08\x08\x08\x08\x08", 0), (b"\n", b"\r\n", 5)], &[b"a\tbc\n"]),
    ("erase a tab after a control character", [0, 0, 0, 0], 100, &[(b"\x01z\t", b"^Az\t", 0), (b"\x7f", b"\x08\x08\x08\x08\x08", 0), (b"\n", b"\r\n", 3)], &[b"\x01z\n"]),
    ("erase bytes", [0, 0, 0, 0], 100, &[(b"a\xc3\xa9", b"a\xc3\xa9", 0), (b"\x7f", b"\x08 \x08", 0), (b"\n", b"\r\n", 3)], &[b"a\xc3\n"]),
    ("erase a character", [0, IUTF8, 0, 0], 100, &[(b"a\xc3\xa9\xe2\x82\xac", b"a\xc3\xa9\xe2\x82\xac", 0), (b"\x7f", b"\x08 \x08", 0), (b"\x7f", b"\x08 \x08", 0), (b"b\n", b"b\r\n", 3)], &[b"ab\n"]),
    ("erase half a character", [0, IUTF8, 0, 0], 100, &[(b"\x82\x82", b"\x82\x82", 0), (b"\x7f", b"", 0), (b"\n", b"\r\n", 3)], &[b"\x82\x82\n"]),
    ("erase without ECHOE", [0, 0, ECHOE, 0], 100, &[(b"ab", b"ab", 0), (b"\x7f", b"^?", 0), (b"\n", b"\r\n", 2)], &[b"a\n"]),
    ("erase with ECHOPRT", [0, 0, 0, ECHOPRT], 100, &[(b"abc", b"abc", 0), (b"\x7f", b"\\c", 0), (b"\x7f", b"b", 0), (b"d", b"/d", 0), (b"\n", b"\r\n", 3)], &[b"ad\n"]),
    ("word erase", [0, 0, 0, 0], 100, &[(b"one two  ", b"one two  ", 0), (b"\x17", b"\x08 \x08\x08 \x08\x08 \x08\x08 \x08\x08 \x08", 0), (b"\x17", b"\x08 \x08\x08 \x08\x08 \x08\x08 \x08", 0), (b"\x17", b"", 0), (b"z\n", b"z\r\n", 2)], &[b"z\n"]),
    ("word erase, signs", [0, 0, 0, 0], 100, &[(b"a b_c.d-+", b"a b_c.d-+", 0), (b"\x17", b"\x08 \x08\x08 \x08\x08 \x08", 0), (b"\x17", b"\x08 \x08\x08 \x08\x08 \x08\x08 \x08", 0), (b"\n", b"\r\n", 3)], &[b"a \n"]),
    ("word erase of UTF-8", [0, IUTF8, 0, 0], 100, &[(b"a \xc3\xa9t\xc3\xa9", b"a \xc3\xa9t\xc3\xa9", 0), (b"\x17", b"\x08 \x08\x08 \x08\x08 \x08", 0), (b"\n", b"\r\n", 3)], &[b"a \n"]),
    ("word erase without IEXTEN", [0, 0, IEXTEN, 0], 100, &[(b"ab\x17", b"ab^W", 0), (b"\n", b"\r\n", 4)], &[b"ab\x17\n"]),
    ("kill", [0, 0, 0, 0], 100, &[(b"a\x01b\t", b"a^Ab\t", 0), (b"\x15", b"\x08\x08\x08\x08\x08 \x08\x08 \x08\x08 \x08\x08 \x08", 0), (b"c\n", b"c\r\n", 2)], &[b"c\n"]),
    ("kill without ECHOKE", [0, 0, ECHOKE, 0], 100, &[(b"abc", b"abc", 0), (b"\x15", b"^U\r\n", 0), (b"d\n", b"d\r\n", 2)], &[b"d\n"]),
    ("kill without ECHOK", [0, 0, ECHOK, 0], 100, &[(b"abc", b"abc", 0), (b"\x15", b"^U", 0), (b"d\n", b"d\r\n", 2)], &[b"d\n"]),
    ("kill without echo", [0, 0, ECHO, 0], 100, &[(b"abc", b"", 0), (b"\x15", b"", 0), (b"d\n", b"", 2)], &[b"d\n"]),
    ("kill, then erase", [0, 0, 0, 0], 100, &[(b"ab\nc", b"ab\r\nc", 3), (b"\x15", b"\x08 \x08", 3), (b"\x7f", b"", 3), (b"\n", b"\r\n", 4)], &[b"ab\n", b"\n"]),
    ("reprint", [0, 0, 0, 0], 100, &[(b"ab\x01", b"ab^A", 0), (b"\x12", b"^R\r\nab^A", 0), (b"c\n", b"c\r\n", 5)], &[b"ab\x01c\n"]),
    ("reprint without echo", [0, 0, ECHO, 0], 100, &[(b"ab\x12", b"", 0), (b"c\n", b"", 5)], &[b"ab\x12c\n"]),
    ("literal next", [0, 0, 0, 0], 100, &[(b"a\x16", b"a^\x08", 0), (b"\x03", b"^C", 0), (b"\x16\x7f", b"^\x08^?", 0), (b"\x16\x16", b"^\x08^V", 0), (b"\n", b"\r\n", 5)], &[b"a\x03\x7f\x16\n"]),
    ("literal end of line", [0, 0, 0, 0], 100, &[(b"a\x16\n", b"a^\x08^J", 0), (b"b\n", b"b\r\n", 4)], &[b"a\nb\n"]),
    ("literal carriage return", [0, 0, 0, 0], 100, &[(b"a\x16\r", b"a^\x08^M", 0), (b"b\n", b"b\r\n", 4)], &[b"a\rb\n"]),
    ("literal next without ECHOCTL", [0, 0, ECHOCTL, 0], 100, &[(b"a\x16", b"a", 0), (b"\x01", b"\x01", 0), (b"\n", b"\r\n", 3)], &[b"a\x01\n"]),
    ("literal next without IEXTEN", [0, 0, IEXTEN, 0], 100, &[(b"a\x16", b"a^V", 0), (b"\n", b"\r\n", 3)], &[b"a\x16\n"]),
    ("end of file", [0, 0, 0, 0], 100, &[(b"\x04", b"", 0)], &[b""]),
    ("end of file after text", [0, 0, 0, 0], 100, &[(b"abc\x04", b"abc", 3)], &[b"abc"]),
    ("end of file twice", [0, 0, 0, 0], 100, &[(b"abc\x04\x04d\n", b"abcd\r\n", 5)], &[b"abc", b""]),
    ("end of file where a read ends", [0, 0, 0, 0], 3, &[(b"abc\x04d\n", b"abcd\r\n", 5)], &[b"abc", b"d\n"]),
    ("end of file inside", [0, 0, 0, 0], 8, &[(b"ab\x04cd\n", b"abcd\r\n", 5)], &[b"ab", b"cd\n"]),
    ("end of file as text", [0, 0, 0, 0], 100, &[(b"a\x16\x04\n", b"a^\x08^D\r\n", 3)], &[b"a\x04\n"]),
    ("no end of file character", [0, 0, 0, 0], 100, &[(b"a\x00b\n", b"a^@b\r\n", 4)], &[b"a\x00b\n"]),
    ("echo of control characters", [0, 0, ISIG, 0], 100, &[(b"\x01\x03\x1b[A\x7f\t.\x1c\n", b"^A^C^[[A\x08 \x08\t.^\\\r\n", 8)], &[b"\x01\x03\x1b[\t.\x1c\n"]),
    ("echo without ECHOCTL", [0, 0, ISIG | ECHOCTL, 0], 100, &[(b"\x01\x1b[A\t.\n", b"\x01\x1b[A\t.\r\n", 7)], &[b"\x01\x1b[A\t.\n"]),
    ("new line without ICANON", [0, 0, ICANON, 0], 100, &[(b"a\nb\rc", b"a^Jb\r\nc", 5)], &[b"a\nb\nc"]),
    ("new line without ICANON, as carriage return", [0, INLCR, ICANON, 0], 100, &[(b"a\nb\rc", b"a^Mb\r\nc", 5)], &[b"a\rb\nc"]),
    ("new line without ICANON and ECHOCTL", [0, 0, ICANON | ECHOCTL, 0], 100, &[(b"a\nb\rc", b"a\r\nb\r\nc", 5)], &[b"a\nb\nc"]),
    ("no echo", [0, 0, ECHO, 0], 100, &[(b"abc\x7f", b"", 0), (b"\n", b"", 3)], &[b"ab\n"]),
    ("no echo but ECHONL", [0, 0, ECHO, ECHONL], 100, &[(b"abc", b"", 0), (b"\n", b"\r\n", 4)], &[b"abc\n"]),
    ("carriage return as it is", [ICRNL, 0, 0, 0], 100, &[(b"ab\r", b"ab^M", 0), (b"c\n", b"c\r\n", 5)], &[b"ab\rc\n"]),
    ("carriage return ignored", [0, IGNCR, 0, 0], 100, &[(b"ab\r", b"ab", 0), (b"c\n", b"c\r\n", 4)], &[b"abc\n"]),
    ("new line as carriage return", [ICRNL, INLCR, 0, 0], 100, &[(b"ab\n", b"ab^M", 0), (b"c", b"c", 0)], &[]),
    ("stop and start keys", [0, 0, 0, 0], 100, &[(b"a\x13", b"", 0), (b"b", b"", 0), (b"c", b"", 0), (b"\x11", b"abc", 0), (b"d\n", b"d\r\n", 5)], &[b"abcd\n"]),
    ("stop and any key", [0, IXANY, 0, 0], 100, &[(b"a\x13", b"", 0), (b"b", b"ab", 0), (b"\n", b"\r\n", 3)], &[b"ab\n"]),
    ("stop and start as text", [IXON, 0, 0, 0], 100, &[(b"a\x13", b"a^S", 0), (b"\x11", b"^Q", 0), (b"\n", b"\r\n", 4)], &[b"a\x13\x11\n"]),
    ("interrupt with nobody there", [0, 0, 0, 0], 100, &[(b"ab", b"ab", 0), (b"\x03", b"^C", 0), (b"c\n", b"c\r\n", 2)], &[b"c\n"]),
    ("interrupt in one write", [0, 0, 0, 0], 100, &[(b"ab\x03c\n", b"^Cc\r\n", 2)], &[b"c\n"]),
    ("interrupt with NOFLSH", [0, 0, 0, NOFLSH], 100, &[(b"ab", b"ab", 0), (b"\x03", b"^C", 0), (b"c\n", b"c\r\n", 4)], &[b"abc\n"]),
    ("interrupt starts output", [0, 0, 0, 0], 100, &[(b"a\x13", b"", 0), (b"b", b"", 0), (b"\x03", b"^C", 0), (b"c\n", b"c\r\n", 2)], &[b"c\n"]),
    ("quit and suspend", [0, 0, 0, 0], 100, &[(b"ab\x1c", b"^\\", 0), (b"cd\x1a", b"^Z", 0), (b"\n", b"\r\n", 1)], &[b"\n"]),
    ("high bytes", [0, 0, 0, 0], 100, &[(b"\xff\x80\xa0\n", b"\xff\x80\xa0\r\n", 4)], &[b"\xff\x80\xa0\n"]),
    ("a backspace in the text", [0, 0, 0, 0], 100, &[(b"ab\x08\x16\x08", b"ab^H^\x08^H", 0), (b"\x7f", b"\x08 \x08\x08 \x08", 0), (b"\n", b"\r\n", 4)], &[b"ab\x08\n"]),
];

#[test]
fn a_typed_line_is_edited_and_echoed_as_on_linux() {
    for &(name, [ioff, ion, loff, lon], size, keys, reads) in TYPED {
        let mut r = rig();
        r.modes(|t| (t.iflag, t.lflag) = (t.iflag & !ioff | ion, t.lflag & !loff | lon));
        for &(key, echo, waiting) in keys {
            assert_eq!(text(&r.keys(key)), text(echo), "{name}: the echo of {}", text(key));
            assert_eq!(r.waiting(), waiting, "{name}: FIONREAD after {}", text(key));
        }
        for &want in reads {
            assert_eq!(r.read(size).map(|b| text(&b)), Ok(text(want)), "{name}");
        }
        if reads.last().map_or(true, |r| !r.is_empty()) {
            assert_eq!(r.read(size), Err(EAGAIN), "{name}: nothing more");
        }
    }
}

/// The case; c_oflag bits cleared and set; what is written; what comes.
const WRITTEN: &[(&str, u32, u32, &[u8], &[u8])] = &[
    ("as it is by default", 0, 0, b"a\nb\r\nc\td\n", b"a\r\nb\r\r\nc\td\r\n"),
    ("no OPOST", OPOST, 0, b"a\nb\r\nc\td\n", b"a\nb\r\nc\td\n"),
    ("no ONLCR", ONLCR, 0, b"a\nb\r\n", b"a\nb\r\n"),
    ("OCRNL", ONLCR, OCRNL, b"a\rb\n", b"a\nb\n"),
    ("OCRNL and ONLCR", 0, OCRNL, b"a\rb\n", b"a\nb\r\n"),
    ("ONOCR", 0, ONOCR, b"\ra\r\rb\n\rc", b"a\rb\r\nc"),
    ("ONLRET", ONLCR, ONLRET | ONOCR, b"ab\n\rc\r", b"ab\nc\r"),
    ("tabs", 0, XTABS, b"\ta\tabcdefg\tabcdefgh\t|\n\t|\x08\x08\t|\r\t|", b"        a       abcdefg abcdefgh        |\r\n        |\x08\x08 |\r        |"),
    ("tabs after control characters", 0, XTABS, b"\x1b[1m\t|\x01\x02\t|", b"\x1b[1m     |\x01\x02       |"),
    ("tabs after UTF-8", 0, XTABS, b"\xc3\xa9\t|", b"\xc3\xa9      |"),
];

#[test]
fn output_is_processed_as_on_linux() {
    for &(name, off, on, written, shown) in WRITTEN {
        let mut r = rig();
        r.modes(|t| t.oflag = t.oflag & !off | on);
        assert_eq!(r.print(written), written.len(), "{name}");
        assert_eq!(text(&r.shown()), text(shown), "{name}");
    }
    let mut r = rig();
    r.modes(|t| (t.oflag, t.iflag) = (t.oflag | XTABS, t.iflag | IUTF8));
    r.print(b"\xc3\xa9\t|");
    assert_eq!(r.shown(), b"\xc3\xa9       |");
    // Echo stands where the prompt left off.
    r.print(b"\n$ ");
    r.shown();
    assert_eq!(r.keys(b"a\t"), b"a     ");
    assert_eq!(r.keys(b"\x7f"), b"\x08\x08\x08\x08\x08");
}

#[test]
fn the_other_ends_of_a_line() {
    let mut r = rig();
    r.modes(|t| (t.cc[11], t.cc[16]) = (b';', b'|'));
    assert_eq!(r.keys(b"a;b|c"), b"a;b|c");
    assert_eq!((r.read(100).unwrap(), r.read(100).unwrap()), (b"a;".to_vec(), b"b|".to_vec()));
    r.modes(|t| t.lflag &= !IEXTEN);
    r.keys(b"d|e;");
    assert_eq!(r.read(100).unwrap(), b"cd|e;");
    // Other characters for the same things; 0 is none.
    r.modes(|t| {
        t.lflag |= IEXTEN;
        (t.cc[2], t.cc[4], t.cc[0]) = (8, b'q', 0);
    });
    assert_eq!(r.keys(b"xy\x08\x7f\x03q"), b"xy\x08 \x08^?^C");
    assert_eq!(r.read(100).unwrap(), b"x\x7f\x03");
}

#[test]
fn a_change_between_lines_and_raw_keeps_what_was_typed() {
    let mut r = rig();
    r.keys(b"ab\ncd\x04ef");
    r.raw(1, 0);
    assert_eq!((r.mask(End::Slave), r.waiting()), (5, 8));
    assert_eq!(r.read(100).unwrap(), b"ab\ncd\0ef", "the end of file is a 0 to a raw read");

    let mut r = rig();
    r.raw(1, 0);
    r.keys(b"abc");
    r.modes(|t| t.lflag |= ICANON | ECHO);
    assert_eq!((r.mask(End::Slave), r.waiting()), (5, 3));
    // What was typed raw cannot be erased any more.
    assert_eq!(r.keys(b"d\x7f\x7f\x7f\n"), b"d\x08 \x08\r\n");
    assert_eq!((r.read(100).unwrap(), r.read(100).unwrap()), (b"abc".to_vec(), b"\n".to_vec()));

    // A change of anything else keeps the line and its place.
    let mut r = rig();
    r.keys(b"abc");
    r.modes(|t| t.lflag &= !ECHO);
    assert_eq!(r.keys(b"\x7fd\n"), b"");
    assert_eq!(r.read(100).unwrap(), b"abd\n");
}

#[test]
fn raw_reads_follow_vmin_and_vtime() {
    const DS: u64 = 100_000_000;
    let mut r = rig();
    let none: Result<Vec<u8>, i32> = Ok(Vec::new());
    let read = |r: &Rig, len, over| r.pair.borrow_mut().read(len, over);
    let when = |r: &Rig, now, was| r.pair.borrow().deadline(now, was);
    // Neither: what there is, at once.
    r.raw(0, 0);
    assert_eq!((read(&r, 9, None), when(&r, 0, None)), (none.clone(), None));
    // VTIME alone: that long for the first byte, non-blocking or not said by EAGAIN.
    r.raw(0, 5);
    assert_eq!(read(&r, 9, None), Err(EAGAIN));
    assert_eq!(read(&r, 9, Some(Over::NonBlocking)), Err(EAGAIN));
    assert_eq!(when(&r, 7, None), Some(7 + 5 * DS));
    assert_eq!(when(&r, 9 * DS, Some(7 + 5 * DS)), Some(7 + 5 * DS), "a look does not begin it again");
    assert_eq!(read(&r, 9, Some(Over::Time)), none);
    // VMIN alone: that many, or as many as the read can take, however long it lasts.
    r.raw(3, 0);
    r.pair.borrow_mut().type_in(b"ab", 0);
    assert_eq!((read(&r, 9, None), r.mask(End::Slave), when(&r, 0, None)), (Err(EAGAIN), 4, None));
    assert_eq!(read(&r, 1, None), Ok(b"a".to_vec()));
    assert_eq!(read(&r, 9, Some(Over::NonBlocking)), Ok(b"b".to_vec()));
    // Both: the time runs from the last byte, once there is one.
    r.raw(3, 5);
    assert_eq!(when(&r, 0, None), None);
    r.pair.borrow_mut().type_in(b"a", 2 * DS);
    assert_eq!((r.mask(End::Slave), read(&r, 9, None)), (5, Err(EAGAIN)));
    let first = when(&r, 2 * DS, None);
    assert_eq!(first, Some(7 * DS));
    r.pair.borrow_mut().type_in(b"b", 4 * DS);
    assert_eq!(when(&r, 4 * DS, first), Some(9 * DS));
    assert_eq!(read(&r, 9, Some(Over::Time)), Ok(b"ab".to_vec()));
    // Somebody else took the bytes meanwhile: it is not the end of the file.
    assert_eq!((read(&r, 9, Some(Over::Time)), when(&r, 9 * DS, Some(9 * DS))), (Err(EAGAIN), None));
}

#[test]
fn a_line_too_long_still_ends() {
    let mut r = rig();
    let mut echoed = 0;
    for k in 0..50u8 {
        echoed += r.keys(&[b'a' + k % 26; 100]).len();
    }
    assert_eq!((echoed, r.mask(End::Slave)), (5000, 4));
    r.keys(b"\n");
    let line = r.read(9000).unwrap();
    assert_eq!((line.len(), line[4094], line[4095]), (4096, b'o', b'\n'), "the first 4095 bytes and the end");
    assert_eq!(r.read(9000), Err(EAGAIN));
}

/// Erasing costs no more on a long line: the runtime serves nobody else meanwhile.
#[test]
fn keys_that_erase_do_not_walk_the_line() {
    for (what, keys) in [(&b"a"[..], &b"\t\x7f"[..]), (b"\x80", b"\x7f\x7f")] {
        let best = |line: usize| {
            let time = |_| {
                let mut r = rig();
                r.modes(|t| t.iflag |= IUTF8);
                r.keys(&what.repeat(line));
                let begin = std::time::Instant::now();
                for _ in 0..8 {
                    r.keys(&keys.repeat(2048));
                }
                begin.elapsed().as_nanos()
            };
            (0..9).map(time).min().unwrap()
        };
        let (short, long) = (best(10), best(4000));
        assert!(long < short * 10, "{short} ns and {long} ns");
    }
}

#[test]
fn a_program_that_does_not_read_stops_the_typist_and_loses_nothing() {
    let mut r = rig();
    r.raw(1, 0);
    let (mut typed, mut k) = (Vec::new(), 0u32);
    loop {
        let some: Vec<u8> = (0..1000).map(|_| { k += 1; k as u8 }).collect();
        let n = r.pair.borrow_mut().type_in(&some, 0);
        typed.extend(&some[..n]);
        if n < 1000 {
            break;
        }
    }
    assert_eq!((typed.len(), r.waiting(), r.mask(End::Master)), (4095 + 8192, 4095, 0));
    assert!(!r.pair.borrow().takes_whole(1));
    let mut read = Vec::new();
    while let Ok(b) = r.read(777) {
        read.extend(b);
    }
    assert!(read == typed);
    assert_eq!(r.mask(End::Master), 4);
    // No write takes more than a slice, whatever a program asks for.
    assert_eq!(r.pair.borrow_mut().type_in(&[b'x'; 100_000], 0), SLICE);
}

#[test]
fn full_output_waits_whole_and_never_splits_a_new_line() {
    let mut r = rig();
    let mut took = 0;
    loop {
        match r.print(&[b'\n'; 333]) {
            0 => break,
            n => took += n,
        }
    }
    assert_eq!((2 * took, r.mask(End::Slave)), (OUT_CAP, 0));
    // Echo waits too, and comes once there is room.
    assert_eq!(r.pair.borrow_mut().type_in(b"ab", 0), 2);
    let all = r.shown();
    assert!(all.chunks(2).all(|c| c == b"\r\n") && all.len() == OUT_CAP);
    assert_eq!((r.shown(), r.mask(End::Slave)), (b"ab".to_vec(), 4));
    // One byte short of a pair: the pair waits whole, and so does a tab as spaces.
    r.modes(|t| t.oflag |= XTABS);
    assert_eq!(r.print(&vec![b'x'; OUT_CAP - 1]), OUT_CAP - 1);
    assert_eq!((r.print(b"\n"), r.print(b"\t"), r.mask(End::Slave)), (0, 0, 0));
    assert_eq!(r.print(b"y"), 1);
    r.shown();
    // A short write of a program that waits goes in one piece, and leaves no trace before.
    r.print(b"\r");
    r.print(&vec![b'x'; OUT_CAP - 4]);
    assert_eq!(r.pair.borrow_mut().write(b"abc\tde", ROOM, true), 0);
    r.shown();
    assert_eq!(r.pair.borrow_mut().write(b"abc\tde", ROOM, true), 6);
    // What the writer may keep in the heap bounds it as well.
    r.shown();
    assert_eq!(r.pair.borrow_mut().write(b"abcdef", 4, false), 4);
    assert_eq!(r.pair.borrow().poll(End::Slave, 4), 0);
}

#[test]
fn stopped_output_waits() {
    let me = leader(TREE);
    let mut r = rig();
    r.keys(b"\x13");
    assert_eq!((r.print(b"x"), r.mask(End::Slave)), (0, 0));
    r.keys(b"\x11");
    assert_eq!((r.print(b"x"), r.shown()), (1, b"x".to_vec()));
    // Clearing IXON starts it.
    r.keys(b"\x13");
    r.modes(|t| t.iflag &= !IXON);
    assert_eq!((r.print(b"x"), r.shown()), (1, b"x".to_vec()));
    // TCOOFF is not ended by the start key.
    r.modes(|t| t.iflag |= IXON);
    assert_eq!(r.slave(&me, TCXONC, 0, &[]), Answer::Value(0));
    r.keys(b"\x11");
    assert_eq!(r.print(b"x"), 0);
    r.slave(&me, TCXONC, 1, &[]);
    assert_eq!((r.print(b"x"), r.shown()), (1, b"x".to_vec()));
    // TCIOFF and TCION send the two characters.
    r.slave(&me, TCXONC, 2, &[]);
    r.slave(&me, TCXONC, 3, &[]);
    assert_eq!(r.shown(), b"\x13\x11");
    assert_eq!(r.slave(&me, TCXONC, 9, &[]), Answer::Value(EINVAL));
    // The master's own.
    r.master(&me, TCXONC, 0, &[]);
    let n = r.pair.borrow_mut().type_in(b"x", 0);
    assert_eq!((n, r.mask(End::Master)), (0, 0));
    r.master(&me, TCXONC, 1, &[]);
    assert_eq!(r.keys(b"x"), b"x");
}

#[test]
fn flushes_drop_each_ends_part() {
    let me = leader(TREE);
    let mut r = rig();
    r.keys(b"ab\ncd");
    assert_eq!(r.slave(&me, TCFLSH, 0, &[]), Answer::Value(0));
    assert_eq!((r.mask(End::Slave), r.waiting()), (4, 0));
    r.keys(b"ef\n");
    assert_eq!(r.read(100).unwrap(), b"ef\n");
    r.keys(b"gh\n");
    let t = r.pair.borrow().termios.bytes();
    r.slave(&me, TCSETSF, 0, &t[..36]);
    assert_eq!(r.read(100), Err(EAGAIN));
    // The program's output is with the other end already, up to a buffer of it.
    r.print(b"out");
    r.slave(&me, TCFLSH, 1, &[]);
    assert_eq!(r.shown(), b"out");
    r.print(&[b'x'; 9000]);
    r.slave(&me, TCFLSH, 2, &[]);
    assert_eq!(r.shown().len(), 4095);
    r.print(b"out");
    r.master(&me, TCFLSH, 0, &[]);
    assert_eq!(r.mask(End::Master), 4);
    assert_eq!(r.slave(&me, TCFLSH, 3, &[]), Answer::Value(EINVAL));
}

#[test]
fn termios_has_linuxs_layout_and_speeds() {
    let me = leader(TREE);
    let mut r = rig();
    let first = [0x500u32, 5, 0xbf, 0x8a3b].map(u32::to_le_bytes).concat();
    let cc = [3u8, 0x1c, 0x7f, 0x15, 4, 0, 1, 0, 0x11, 0x13, 0x1a, 0, 0x12, 0x0f, 0x17, 0x16, 0, 0, 0];
    let want = [&first[..], &[0], &cc].concat();
    assert_eq!(r.slave(&me, TCGETS, 0, &[]), Answer::Bytes(want.clone()));
    assert_eq!(r.master(&me, TCGETS, 0, &[]), Answer::Bytes(want));
    let speeds = |r: &mut Rig, cflag: u32, two: Option<(u32, u32)>| {
        let mut b = r.pair.borrow().termios.bytes();
        b[8..12].copy_from_slice(&cflag.to_le_bytes());
        if let Some((i, o)) = two {
            b[36..40].copy_from_slice(&i.to_le_bytes());
            b[40..44].copy_from_slice(&o.to_le_bytes());
        }
        assert_eq!(r.slave(&leader(TREE), if two.is_some() { TCSETS2 } else { TCSETS }, 0, &b), Answer::Value(0));
        let Answer::Bytes(b) = r.slave(&leader(TREE), TCGETS2, 0, &[]) else { panic!() };
        assert_eq!(b.len(), 44);
        let w = |at: usize| u32::from_le_bytes(b[at..at + 4].try_into().unwrap());
        (w(8), w(36), w(40))
    };
    // Eight bits and no parity whatever is asked.
    assert_eq!(speeds(&mut r, 0xd | 0x20 | 0x100, None), (0xbd, 9600, 9600));
    assert_eq!(speeds(&mut r, 0x10b0, Some((12345, 12345))), (0x10b0, 12345, 12345));
    assert_eq!(speeds(&mut r, 0x1002, None), (0x10b2, 115200, 115200));
    assert_eq!(speeds(&mut r, 0xf | 0xd << 16, None), (0xd00bf, 9600, 38400));
    assert_eq!(speeds(&mut r, 0, None), (0xb0, 0, 0));
    assert_eq!(speeds(&mut r, 0x100f, None), (0x10bf, 4_000_000, 4_000_000));
    assert_eq!(r.slave(&me, TCSETS, 0, &[]), Answer::Value(EFAULT));
}

#[test]
fn a_new_pair_is_locked_and_seen_by_its_own_tree() {
    let (me, other) = (leader(TREE), leader(7));
    let mut all = Ptys::default();
    assert!(all.idle());
    let pair = all.make(TREE, 1).unwrap();
    assert_eq!(all.open(&pair, &me, O_RDWR), Err(EIO));
    let mut r = Rig { all, pair, groups: Vec::new() };
    assert_eq!((number(r.master(&me, TIOCGPTLCK, 0, &[])), number(r.master(&me, TIOCGPTN, 0, &[]))), (1, 0));
    r.master(&me, TIOCSPTLCK, 0, &[0; 4]);
    assert_eq!(number(r.master(&me, TIOCGPTLCK, 0, &[])), 0);
    let second = r.all.make(7, 2).unwrap();
    assert_eq!((r.all.list(TREE, &me), r.all.list(7, &other)), (vec![0], vec![1]));
    assert!(r.all.seen(0, 7, &other).is_none() && r.all.seen(5, TREE, &me).is_none());
    // Its own terminal is seen wherever the process stands.
    let pair = r.pair.clone();
    r.all.open(&pair, &me, O_RDWR).unwrap();
    assert!(r.all.seen(0, 7, &member(9, 9, TREE)).is_some());
    // A number is free again once nobody holds the pair.
    pair.borrow_mut().close(End::Master);
    r.all.settle();
    assert!(r.all.seen(0, TREE, &me).is_none());
    assert_eq!(r.all.make(TREE, 1).unwrap().borrow().number, 2, "its slave is still open");
    pair.borrow_mut().close(End::Slave);
    r.all.settle();
    assert_eq!(r.all.make(TREE, 1).unwrap().borrow().number, 0);
    second.borrow_mut().close(End::Master);
}

#[test]
fn pairs_are_bounded() {
    let mut all = Ptys::default();
    // (An app's processes whose parents have ended are trees of their own.)
    let held: Vec<_> = (0..MAX_OF_APP as u32).map(|k| all.make(100 + k / 5, 1).unwrap()).collect();
    assert_eq!(all.make(200, 1).err(), Some(ENOSPC));
    let more: Vec<_> = (0..(MAX_PAIRS - MAX_OF_APP) as u32).map(|k| all.make(2, 2 + k / 9).unwrap()).collect();
    assert_eq!(all.make(99, 9).err(), Some(ENOSPC));
    held[3].borrow_mut().close(End::Master);
    all.settle();
    assert_eq!(all.make(99, 9).unwrap().borrow().number, 3);
    held[7].borrow_mut().close(End::Master);
    assert_eq!(all.make(99, 9).unwrap().borrow().number, 7, "also before anything is settled");
    for p in held.iter().chain(&more) {
        p.borrow_mut().close(End::Master);
    }
}

#[test]
fn a_sessions_leader_gets_the_terminal_it_opens() {
    let mut r = rig();
    let pair = r.pair.clone();
    let me = leader(200);
    r.groups = vec![(200, 200), (201, 200), (300, 300)];
    for (who, flags) in [(me, O_RDWR | O_NOCTTY), (me, O_WRONLY), (member(201, 200, 200), O_RDWR)] {
        r.all.open(&pair, &who, flags).unwrap();
        assert!(r.all.terminal(&me).is_none());
    }
    for request in [TIOCGPGRP, TIOCGSID, TIOCNOTTY] {
        assert_eq!(r.slave(&me, request, 0, &[]), Answer::Value(ENOTTY));
    }
    assert_eq!(r.slave(&me, TIOCSPGRP, 0, &200u32.to_le_bytes()), Answer::Value(ENOTTY));
    assert_eq!((number(r.master(&me, TIOCGPGRP, 0, &[])), r.master(&me, TIOCGSID, 0, &[])), (0, Answer::Value(ENOTTY)));
    assert_eq!(r.all.stat(&me), (0, -1));

    r.all.open(&pair, &me, O_RDWR).unwrap();
    let child = member(201, 201, 200);
    assert_eq!(r.all.stat(&child), (136 << 8, 200));
    assert_eq!((number(r.slave(&child, TIOCGPGRP, 0, &[])), number(r.slave(&child, TIOCGSID, 0, &[]))), (200, 200));
    // Only a group of the session may stand in front.
    let front = |r: &mut Rig, who: &Caller, g: i32| r.slave(who, TIOCSPGRP, 0, &g.to_le_bytes());
    for (g, want) in [(201, 0), (300, EPERM), (999, ESRCH), (0, ESRCH), (-3, EINVAL)] {
        assert_eq!(front(&mut r, &child, g), Answer::Value(want), "{g}");
    }
    assert_eq!(r.slave(&child, TIOCSPGRP, 0, &[]), Answer::Value(EFAULT));
    assert_eq!(number(r.master(&leader(TREE), TIOCGPGRP, 0, &[])), 201, "the master may always ask");
    // Another session does not get it, nor a second one this session.
    let stranger = leader(300);
    r.all.open(&pair, &stranger, O_RDWR).unwrap();
    assert!(r.all.terminal(&stranger).is_none());
    assert_eq!(r.slave(&stranger, TIOCSCTTY, 0, &[]), Answer::Value(EPERM));
    assert_eq!((r.slave(&me, TIOCSCTTY, 0, &[]), r.slave(&child, TIOCSCTTY, 0, &[])), (Answer::Value(0), Answer::Value(EPERM)));
    let other = r.all.make(TREE, 1).unwrap();
    assert_eq!(r.all.ioctl(&other, End::Slave, &me, true, TIOCSCTTY, 0, None, &|_| None), Answer::Value(EPERM));
    // A child that gives it up is alone in that; the leader gives it up for all.
    assert_eq!(r.slave(&child, TIOCNOTTY, 0, &[]), Answer::Apart);
    let apart = Caller { apart: true, ..child };
    assert_eq!((r.all.stat(&apart), r.slave(&apart, TIOCGPGRP, 0, &[])), ((0, -1), Answer::Value(ENOTTY)));
    assert!(r.all.terminal(&me).is_some() && r.signals().is_empty());
    assert_eq!(r.slave(&me, TIOCNOTTY, 0, &[]), Answer::Value(0));
    assert_eq!(r.signals(), [(To::Group(201), SIGHUP), (To::Group(201), SIGCONT)]);
    assert!(r.all.terminal(&child).is_none());
    // It is nobody's: whoever leads a session may take it, if it may read it.
    assert_eq!(r.all.ioctl(&pair, End::Slave, &stranger, false, TIOCSCTTY, 0, None, &|_| None), Answer::Value(EPERM));
    assert_eq!(r.slave(&stranger, TIOCSCTTY, 0, &[]), Answer::Value(0));
    assert_eq!(number(r.slave(&stranger, TIOCGSID, 0, &[])), 300);
}

#[test]
fn keys_and_sizes_signal_the_group_in_front() {
    let me = leader(200);
    let mut r = rig();
    r.keys(b"\x03");
    assert!(r.signals().is_empty(), "nobody is there");
    let pair = r.pair.clone();
    r.all.open(&pair, &me, O_RDWR).unwrap();
    r.groups = vec![(201, 200)];
    r.slave(&me, TIOCSPGRP, 0, &201u32.to_le_bytes());
    for (key, signo) in [(b"a\x03", SIGINT), (b"a\x1c", SIGQUIT), (b"a\x1a", SIGTSTP)] {
        r.keys(key);
        assert_eq!((r.signals(), r.waiting()), (vec![(To::Group(201), signo)], 0));
    }
    // However many there are in one write, one is to be sent.
    r.keys(&[3; 4000]);
    assert_eq!(r.signals(), [(To::Group(201), SIGINT)]);
    let size = |rows: u16| [rows, 80, 0, 0].map(u16::to_le_bytes).concat();
    for (rows, told) in [(24, true), (24, false), (25, true)] {
        assert_eq!(r.master(&me, TIOCSWINSZ, 0, &size(rows)), Answer::Value(0));
        assert_eq!(r.signals(), if told { vec![(To::Group(201), SIGWINCH)] } else { vec![] });
        assert_eq!(r.slave(&me, TIOCGWINSZ, 0, &[]), Answer::Bytes(size(rows)));
    }
    assert_eq!((r.master(&me, TIOCSIG, SIGINT, &[]), r.master(&me, TIOCSIG, SIGWINCH, &[])), (Answer::Value(0), Answer::Value(EINVAL)));
    assert_eq!(r.signals(), [(To::Group(201), SIGINT)]);
    r.modes(|t| t.lflag &= !ISIG);
    r.keys(b"\x03");
    assert!(r.signals().is_empty());
}

/// What a program behind may do on its terminal, as real Linux (7.2) answered.
#[test]
fn a_program_behind_is_told_to_wait() {
    let mut r = rig();
    let pair = r.pair.clone();
    let (me, job) = (leader(200), member(201, 201, 200));
    r.all.open(&pair, &me, O_RDWR).unwrap();
    r.groups = vec![(200, 200), (201, 200)];
    let who = |r: &Rig| [me, job, member(300, 300, 300), leader(TREE), Caller { apart: true, ..job }].map(|c| r.all.is_behind(&r.pair, &c));
    assert_eq!(who(&r), [false, true, false, false, false], "only the terminal of its own session");
    assert_eq!(r.slave(&me, TIOCSPGRP, 0, &201u32.to_le_bytes()), Answer::Value(0));
    assert_eq!(who(&r), [true, false, false, false, false]);

    // (the signal; whether the caller blocks or ignores it; whether its group is orphaned)
    let all = |signo| [(false, false), (true, false), (false, true), (true, true)].map(|(deaf, orphaned)| behind(signo, deaf, orphaned));
    assert_eq!(all(SIGTTIN), [Behind::Signal, Behind::Refused, Behind::Refused, Behind::Refused]);
    assert_eq!(all(SIGTTOU), [Behind::Signal, Behind::GoesOn, Behind::Refused, Behind::GoesOn]);
    for (request, slave, master) in [
        (TCGETS, false, false), (TCSETS, true, true), (TCSETSF, true, true), (TCSETS2, true, true), (TIOCSPGRP, true, true),
        (TIOCGPGRP, false, false), (TIOCSWINSZ, false, false), (FIONREAD, false, false), (TCSBRK, true, false), (TCXONC, true, false), (TCFLSH, true, false),
    ] {
        assert_eq!([End::Slave, End::Current, End::Master].map(|end| for_front(request, end)), [slave, slave, master], "{request:#x}");
    }
    assert!(!pair.borrow().quiet_behind());
    r.modes(|t| t.lflag |= TOSTOP);
    assert!(pair.borrow().quiet_behind());

    // A hangup leaves nobody behind.
    pair.borrow_mut().close(End::Master);
    r.all.settle();
    assert_eq!(who(&r), [false; 5]);
}

#[test]
fn the_masters_end_hangs_up() {
    let me = leader(200);
    let mut r = rig();
    let pair = r.pair.clone();
    r.all.open(&pair, &me, O_RDWR).unwrap();
    r.groups = vec![(201, 200)];
    r.slave(&me, TIOCSPGRP, 0, &201u32.to_le_bytes());
    r.keys(b"unread\n");
    r.all.settle();
    pair.borrow_mut().close(End::Master);
    assert!(r.all.unsettled());
    let (changed, signals) = r.all.settle();
    assert_eq!((changed.len(), signals), (1, vec![(To::Process(200), SIGHUP), (To::Process(200), SIGCONT)]));
    assert!(!r.all.unsettled());
    assert_eq!((r.mask(End::Slave), r.read(100)), (0x1d, Ok(Vec::new())));
    for (request, want) in [(TCGETS, EIO), (TIOCGWINSZ, EIO), (TIOCSPGRP, ENOTTY), (TIOCGPGRP, EIO), (FIONREAD, EIO), (TIOCSCTTY, EIO)] {
        assert_eq!(r.slave(&me, request, 0, &[0; 4]), Answer::Value(want));
    }
    assert!(r.all.terminal(&me).is_none());
    assert_eq!(r.all.open(&pair, &me, O_RDWR), Err(EIO));
    // The group in front hears of it when the leader has ended.
    r.all.ended(201);
    assert!(r.signals().is_empty());
    r.all.ended(200);
    assert_eq!(r.signals(), [(To::Group(201), SIGHUP), (To::Group(201), SIGCONT)]);
    // Two slaves are open yet: the pair goes with the last.
    pair.borrow_mut().close(End::Slave);
    r.all.settle();
    assert!(!r.all.idle());
    pair.borrow_mut().close(End::Slave);
    r.all.settle();
    assert!(r.all.idle());

    // Both ended before anybody looked.
    let mut r = rig();
    let pair = r.pair.clone();
    r.all.open(&pair, &me, O_RDWR).unwrap();
    pair.borrow_mut().close(End::Master);
    r.all.ended(200);
    assert_eq!(r.signals().iter().filter(|s| s.0 == To::Group(200)).count(), 2);
}

#[test]
fn a_leader_that_ends_leaves_the_terminal() {
    let me = leader(200);
    let mut r = rig();
    let pair = r.pair.clone();
    r.all.open(&pair, &me, O_RDWR).unwrap();
    r.groups = vec![(201, 200)];
    r.slave(&me, TIOCSPGRP, 0, &201u32.to_le_bytes());
    r.all.ended(200);
    assert_eq!(r.signals(), [(To::Group(201), SIGHUP)]);
    assert_eq!((number(r.master(&me, TIOCGPGRP, 0, &[])), r.mask(End::Slave)), (0, 4), "it goes on for whoever has it open");
    // The next leader gets it.
    r.all.open(&pair, &leader(400), O_RDWR).unwrap();
    assert_eq!(r.all.stat(&leader(400)), (136 << 8, 400));
}

#[test]
fn the_slaves_end_and_open_again() {
    let me = leader(TREE);
    let mut all = Ptys::default();
    let pair = all.make(TREE, 1).unwrap();
    let mut r = Rig { all, pair: pair.clone(), groups: Vec::new() };
    r.master(&me, TIOCSPTLCK, 0, &[0; 4]);
    // Before anybody opened it nothing is over, and what is typed waits.
    let master = |len: usize| pair.borrow_mut().read_master(len);
    assert_eq!((r.mask(End::Master), master(9)), (4, Err(EAGAIN)));
    assert_eq!(r.keys(b"hi\n"), b"hi\r\n");
    r.all.open(&pair, &me, O_RDWR | O_NOCTTY).unwrap();
    r.all.open(&pair, &me, O_RDWR | O_NOCTTY).unwrap();
    assert_eq!(r.read(100).unwrap(), b"hi\n");
    r.modes(|t| t.lflag &= !ECHO);
    pair.borrow_mut().close(End::Slave);
    assert_eq!(r.mask(End::Master), 4);
    r.print(b"last");
    pair.borrow_mut().close(End::Current);
    assert_eq!(r.mask(End::Master), 0x15);
    assert_eq!((master(2), master(9)), (Ok(b"la".to_vec()), Ok(b"st".to_vec())));
    assert_eq!((master(9), r.mask(End::Master)), (Err(EIO), 0x14));
    r.all.open(&pair, &me, O_RDWR | O_NOCTTY).unwrap();
    assert_eq!((r.mask(End::Master), master(9)), (4, Err(EAGAIN)));
    assert_eq!(r.keys(b"x"), b"", "the modes stay");
    assert_eq!(r.master(&me, TIOCGPTPEER, O_RDWR, &[]), Answer::Peer(O_RDWR));
}

#[test]
fn requests_at_the_wrong_end() {
    let me = leader(TREE);
    let mut r = rig();
    for (request, want) in [(TIOCGPTN, ENOTTY), (TIOCSPTLCK, ENOTTY), (TIOCGPTPEER, EIO), (TIOCSIG, ENOTTY), (0x54fe, ENOTTY), (TIOCSTI, EIO), (TCSBRK, 0)] {
        assert_eq!(r.slave(&me, request, 2, &[0; 4]), Answer::Value(want), "{request:#x}");
    }
    assert_eq!(r.master(&me, 0x54fe, 0, &[]), Answer::Value(ENOTTY));
    assert_eq!((device(5), device(0x123)), (0x8805, 0x100000 | 0x8800 | 0x23));
}

/// Whatever a program does, nothing panics, and what is kept stays bounded.
#[test]
fn a_key_that_tcflow_sends_waits_for_room_too() {
    let mut r = rig();
    r.raw(1, 0);
    let me = leader(TREE);
    for _ in 0..20_000 {
        assert_eq!(r.master(&me, TCXONC, 2, &[]), Answer::Value(0));
        assert_eq!(r.slave(&me, TCXONC, 2, &[]), Answer::Value(0));
    }
    let p = r.pair.borrow();
    assert_eq!((p.held_by(End::Master), p.held_by(End::Slave)), (4095 + 8192, 20_000));
}

#[test]
fn nothing_an_app_does_ends_the_runtime() {
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut next = |n: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % n
    };
    const KEYS: &[u8] = b"\x00\x03\x04\x08\n\r\t\x11\x12\x13\x15\x16\x17\x1a\x1c\x7f\xc3\xa9\xff ab;";
    for round in 0..200 {
        let mut r = rig();
        let pair = r.pair.clone();
        let me = leader(200);
        r.all.open(&pair, &me, O_RDWR).unwrap();
        r.groups = vec![(200, 200)];
        for _ in 0..300 {
            let some: Vec<u8> = (0..next(if round % 4 == 0 { 5000 } else { 40 })).map(|_| KEYS[next(KEYS.len() as u64) as usize]).collect();
            let len = next(6000) as usize;
            match next(12) {
                0..=3 => {
                    let n = pair.borrow_mut().type_in(&some, next(1 << 40));
                    assert!(n <= some.len());
                }
                4 | 5 => {
                    let (room, whole) = (next(100_000) as usize, next(2) == 0);
                    assert!(pair.borrow_mut().write(&some, room, whole) <= some.len());
                }
                6 => assert!(pair.borrow_mut().read(len, Some(Over::NonBlocking)).map_or(true, |b| b.len() <= len)),
                7 => assert!(pair.borrow_mut().read(len, Some(Over::Time)).map_or(true, |b| b.len() <= len)),
                8 => assert!(pair.borrow_mut().read_master(len).map_or(true, |b| b.len() <= len)),
                9 => {
                    let mut b: Vec<u8> = (0..44).map(|_| next(256) as u8).collect();
                    // Mostly modes that mean something.
                    if next(3) > 0 {
                        b[..36].copy_from_slice(&Termios::default().bytes()[..36]);
                        b[next(4) as usize] ^= 1 << next(8);
                        b[12 + next(3) as usize] ^= 1 << next(8);
                        b[4 + next(2) as usize] ^= 1 << next(8);
                        b[17 + next(17) as usize] = KEYS[next(KEYS.len() as u64) as usize];
                    }
                    assert_eq!(r.slave(&me, [TCSETS, TCSETSF, TCSETS2][next(3) as usize], 0, &b), Answer::Value(0));
                }
                10 => {
                    let end = [End::Master, End::Slave][next(2) as usize];
                    r.ioctl(end, &me, [TCXONC, TCFLSH][next(2) as usize], next(5) as u32, &[]);
                }
                _ => {
                    let request = 0x5400 + next(0x60) as u32;
                    if ![TIOCNOTTY, TCXONC].contains(&request) {
                        r.ioctl([End::Master, End::Slave, End::Current][next(3) as usize], &me, request, next(9) as u32, &some);
                    }
                }
            }
            let _ = (r.mask(End::Master), r.mask(End::Slave), r.waiting(), pair.borrow().deadline(next(1 << 40), None));
            assert!(pair.borrow_mut().measured());
            let p = pair.borrow();
            assert!(p.held_by(End::Slave) <= OUT_CAP + 1 && p.held_by(End::Master) <= 4096 + 8192 + 1);
            drop(p);
            r.signals();
        }
        pair.borrow_mut().close(End::Master);
        assert_eq!(r.mask(End::Slave), 0x1d);
    }
}
