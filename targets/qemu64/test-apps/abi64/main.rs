//! An AArch64 program's signals and processes under the Open Runtime
//! (targets/qemu/test_system.py --arch aarch64): a handler through signal(3)
//! and raise, an SA_SIGINFO handler's siginfo (the 64-bit layout), a SIGSEGV
//! handler that makes the faulting page writable and returns so the write runs
//! again with the SIMD registers intact, and std::process::Command (musl's
//! posix_spawn: clone with CLONE_VM|CLONE_VFORK, execve, pipes, wait4).
//! It also tries the supervisor's timer (the EL0 physical timer, which the
//! AArch64 kernel gives only to the timekeeper: kernel/sel4/aarch64
//! ellis-timer.patch): a read and two writes must each trap (SIGILL, skipped
//! by its handler), and a sleep afterwards must still end on time.
//! On more than one core: a thread spinning in user code takes a signal sent
//! to it, fork copies while another thread writes as from one instant, and
//! another app's fsync does not hold this app's calls. A thread waiting in a
//! call takes its signal too, and one that comes with what the call waits for does
//! not hide that. A supervisor (the program started again through
//! /proc/self/exe, in a session of its own) finds what its command started
//! through /proc and ends the group. A child with one thread spinning and one
//! writing stops, goes on and ends while it is stopped, as a shell's job does;
//! /proc says how long it ran. A program that stops its own group stops who
//! started it. select waits for a pipe and for its time limit. A folder read from
//! its start again shows what is new, and a text of /proc is as of its read.
//! A program in a terminal of its own reads what is typed there and hears of its
//! ^C; a shell there has a job that stops when it reads from behind, and by ^Z.
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, IntoRawFd};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::process::CommandExt;
use std::os::unix::thread::{JoinHandleExt, RawPthread};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// musl's struct sigaction on AArch64.
#[repr(C)]
struct SigAction {
    handler: usize,
    mask: [u64; 16],
    flags: i32,
    restorer: usize,
}
const SA_SIGINFO: i32 = 4;
extern "C" {
    fn signal(sig: i32, handler: usize) -> usize;
    fn raise(sig: i32) -> i32;
    fn sigaction(sig: i32, act: *const SigAction, old: *mut SigAction) -> i32;
    fn mmap(addr: usize, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> usize;
    fn mprotect(addr: usize, len: usize, prot: i32) -> i32;
    fn pthread_kill(t: RawPthread, sig: i32) -> i32;
    fn fork() -> i32;
    fn waitpid(pid: i32, status: *mut i32, options: i32) -> i32;
    fn pipe(fds: *mut i32) -> i32;
    fn read(fd: i32, buf: *mut std::ffi::c_void, len: usize) -> isize;
    fn poll(fds: *mut i32, n: u64, timeout: i32) -> i32;
    fn write(fd: i32, buf: *const std::ffi::c_void, len: usize) -> isize;
    fn select(n: i32, read: *mut u64, write: *mut u64, except: *mut u64, limit: *mut i64) -> i32;
    fn opendir(path: *const std::ffi::c_char) -> *mut std::ffi::c_void;
    fn readdir(dir: *mut std::ffi::c_void) -> *const u8;
    fn rewinddir(dir: *mut std::ffi::c_void);
    fn kill(pid: i32, sig: i32) -> i32;
    fn setsid() -> i32;
    fn umask(mask: u32) -> u32;
    fn getsid(pid: i32) -> i32;
    fn getpgid(pid: i32) -> i32;
    fn prctl(option: i32, ...) -> i32;
    fn ioctl(fd: i32, request: i32, ...) -> i32;
    fn _exit(code: i32) -> !;
}
static HITS: AtomicU64 = AtomicU64::new(0);
static INFO: AtomicU64 = AtomicU64::new(0);
static FAULT: AtomicU64 = AtomicU64::new(0);
static PAGE: AtomicU64 = AtomicU64::new(0);
static ILL: AtomicU64 = AtomicU64::new(0);

extern "C" fn on_usr1(_: i32) {
    HITS.fetch_add(1, Ordering::SeqCst);
}
extern "C" fn on_usr2(sig: i32, info: *const u8, _uc: *const u8) {
    // siginfo_t: si_signo at 0, si_code at 8.
    let code = unsafe { *(info.add(8) as *const i32) };
    INFO.store((sig as u64) << 32 | code as u32 as u64, Ordering::SeqCst);
}
extern "C" fn on_segv(_: i32, info: *const u8, _uc: *const u8) {
    // si_addr: a 64-bit pointer at 16.
    FAULT.store(unsafe { *(info.add(16) as *const u64) }, Ordering::SeqCst);
    unsafe { mprotect(PAGE.load(Ordering::SeqCst) as usize, 4096, 3) };
}
extern "C" fn on_ill(_: i32, _info: *const u8, uc: *mut u8) {
    ILL.fetch_add(1, Ordering::SeqCst);
    // ucontext_t: uc_mcontext (struct sigcontext) at 176: fault_address, regs[31], sp, then pc.
    unsafe { *(uc.add(176 + 8 + 31 * 8 + 8) as *mut u64) += 4 };
}
fn handler(f: usize) -> SigAction {
    SigAction { handler: f, mask: [0; 16], flags: SA_SIGINFO, restorer: 0 }
}

/// seL4's own calls: `svc #1`, dispatched on x7 (kernel/sel4/aarch64 linux-svc.patch; `svc #0` is Linux's). NBRecv and Send.
const SYS_NB_RECV: isize = -8;
const SYS_SEND: isize = -3;
unsafe fn sel4(call: isize, cptr: usize, info: usize) -> usize {
    let badge: usize;
    core::arch::asm!("svc #1", inout("x0") cptr => badge, inout("x1") info => _, inout("x2") 0usize => _,
        inout("x3") 0usize => _, inout("x4") 0usize => _, inout("x5") 0usize => _, inout("x6") 0usize => _,
        inout("x7") call => _, options(nostack));
    badge
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("child") {
        println!("from the child");
        std::process::exit(7);
    }
    // Another process with 192 KiB for /data (within its quota, a quarter
    // of the test volume): whether its fsync worked and how long it took, in µs.
    if std::env::args().nth(1).as_deref() == Some("syncer") {
        let mut f = std::fs::File::create("/data/abi64.sync").expect("create");
        f.write_all(&vec![0x5a; 192 * 1024]).expect("write");
        let start = Instant::now();
        let synced = f.sync_all();
        println!("{} {} {:?}", synced.is_ok(), start.elapsed().as_micros(), synced.err());
        std::process::exit(0);
    }
    // The fault endpoint (runtime/open/sender.rs): this process's only
    // capabilities, one per thread at CNode slot thread + 1. Receiving on
    // one must fault (it may only send), and a message of its own naming a
    // thread that waits in a call must close the app.
    if std::env::args().nth(1).as_deref() == Some("fault-recv") {
        let badge = unsafe { sel4(SYS_NB_RECV, 1, 0) };
        println!("received {:#x}", badge);
        std::process::exit(0);
    }
    if std::env::args().nth(1).as_deref() == Some("fault-forge") {
        let _sleeper = std::thread::spawn(|| std::thread::sleep(Duration::from_secs(20)));
        std::thread::sleep(Duration::from_millis(300));
        // The second thread's endpoint, an unknown-syscall label (2) and no words.
        unsafe { sel4(SYS_SEND, 2, 2 << 12) };
        std::thread::sleep(Duration::from_millis(300));
        println!("survived");
        std::process::exit(0);
    }
    if std::env::args().nth(1).as_deref() == Some("supervise") {
        supervise();
    }
    if std::env::args().nth(1).as_deref() == Some("leave") {
        // Its child outlives it, and is the supervisor's then.
        println!("{}", Command::new("/proc/self/exe").arg("wait").stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_or(0, |c| c.id()));
        std::process::exit(0);
    }
    if std::env::args().nth(1).as_deref() == Some("job") {
        use std::io::Write;
        std::thread::spawn(|| loop {
            std::hint::spin_loop();
        });
        while std::io::stdout().write_all(b"\n").is_ok() {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    if std::env::args().nth(1).as_deref() == Some("wait") {
        std::thread::sleep(Duration::from_secs(20));
        std::process::exit(0);
    }
    if std::env::args().nth(1).as_deref() == Some("starts-editor") {
        let ended = Command::new("/proc/self/exe").arg("editor").status();
        std::process::exit(ended.ok().and_then(|s| s.code()).map_or(1, |c| c + 1));
    }
    if std::env::args().nth(1).as_deref() == Some("editor") {
        unsafe { kill(0, 20) };
        std::process::exit(5);
    }
    if std::env::args().nth(1).as_deref() == Some("soon") {
        std::thread::sleep(Duration::from_millis(100));
        std::process::exit(0);
    }
    if std::env::args().nth(1).as_deref() == Some("shell") {
        shell();
    }
    if std::env::args().nth(1).as_deref() == Some("reader") {
        let mut line = String::new();
        let _ = std::io::stdin().read_line(&mut line);
        println!("{line:?}");
        std::process::exit(5);
    }
    if std::env::args().nth(1).as_deref() == Some("typed") {
        typed();
    }
    unsafe {
        signal(10, on_usr1 as *const () as usize);
        raise(10);
        raise(10);
        println!("abi64: usr1 handler ran {}", HITS.load(Ordering::SeqCst));
        sigaction(12, &handler(on_usr2 as *const () as usize), std::ptr::null_mut());
        raise(12);
        let info = INFO.load(Ordering::SeqCst);
        println!("abi64: siginfo signo {} code {}", info >> 32, info as u32 as i32);
        // A read-only page; its handler makes it writable and the write runs again.
        let page = mmap(0, 4096, 1, 0x22, -1, 0);
        PAGE.store(page as u64, Ordering::SeqCst);
        sigaction(11, &handler(on_segv as *const () as usize), std::ptr::null_mut());
        let x: f64 = std::hint::black_box(1.5);
        std::ptr::write_volatile((page + 8) as *mut u64, 0x5eed);
        let y: f64 = std::hint::black_box(x * 2.0);
        let wrote = std::ptr::read_volatile((page + 8) as *const u64);
        println!("abi64: fault at page+{:#x}, then wrote {:#x}, fp {}", FAULT.load(Ordering::SeqCst).wrapping_sub(page as u64), wrote, y);
    }
    unsafe {
        // The supervisor's timer: each access traps unless the kernel lets this thread program it.
        sigaction(4, &handler(on_ill as *const () as usize), std::ptr::null_mut());
        let mut ctl: u64 = 0x5a;
        core::arch::asm!("mrs {0}, cntp_ctl_el0", inout(reg) ctl);
        core::arch::asm!("msr cntp_tval_el0, {0}", in(reg) 1u64);
        core::arch::asm!("msr cntp_ctl_el0, {0}", in(reg) 0u64);
        println!("abi64: physical timer refused {} of 3, read {:#x}", ILL.load(Ordering::SeqCst), ctl);
    }
    let start = std::time::Instant::now();
    std::thread::sleep(std::time::Duration::from_millis(100));
    let slept = start.elapsed().as_millis();
    println!("abi64: a 100 ms sleep took 100 to 1000 ms {}", (100..1000).contains(&slept));
    let status = Command::new("/apps/abi64").arg("child").stdout(Stdio::null()).status();
    println!("abi64: child exit {:?}", status.ok().and_then(|s| s.code()));
    let out = Command::new("/apps/abi64").arg("child").output();
    println!("abi64: child said {:?}", out.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default());
    println!("abi64: missing program refused {}", Command::new("/apps/no-such-program").status().is_err());
    // A file in its own /data, made durable: test_system.py then looks for
    // these bytes on the raw disk, where the encrypted volume must not show them.
    let marker = b"VIOLET-PLAINTEXT-MARKER-abi64-0123456789";
    let kept = std::fs::File::create("/data/abi64").and_then(|mut f| {
        f.write_all(marker)?;
        f.sync_all()
    });
    let back = std::fs::read("/data/abi64").ok();
    println!("abi64: /data marker kept {} read back {}", kept.is_ok(), back.as_deref() == Some(&marker[..]));
    spinner();
    waiter();
    end_of_output();
    selects();
    files();
    read_late();
    let out = Command::new("/proc/self/exe").arg("supervise").output();
    println!("abi64: {}", out.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default());
    stops();
    println!("abi64: a program in a terminal said {:?}", in_a_terminal("typed", [b"hellp\x7fo\r", b"\x03"]).unwrap_or_else(|e| e.to_string()));
    println!("abi64: a shell in a terminal said {:?}", in_a_terminal("shell", [b"a\x1a", b"hello\r"]).unwrap_or_else(|e| e.to_string()));
    fork_while_writing();
    sync_beside();
    let refused = |mode: &str, alive: &str| {
        let out = Command::new("/apps/abi64").arg(mode).output();
        out.is_ok_and(|o| !o.status.success() && !String::from_utf8_lossy(&o.stdout).contains(alive))
    };
    println!("abi64: fault endpoint receive refused {}", refused("fault-recv", "received"));
    println!("abi64: a forged message for a waiting thread closed the app {}", refused("fault-forge", "survived"));
    // The network bridge (component 28, services/net): a name answered by
    // the phone's resolver there, and a TCP echo through the socket pages
    // it alone maps (the emulator's host relay serves them: test_system.py
    // maps the name to an echo server on the Mac).
    let echo = std::net::TcpStream::connect("bridge-echo.test:7").and_then(|mut s| {
        s.set_read_timeout(Some(Duration::from_secs(10)))?;
        if unsafe { read(s.as_raw_fd(), [0u8; 1].as_mut_ptr().cast(), 0) } != 0 {
            return Err(std::io::Error::other("a read of no bytes waited for some"));
        }
        s.write_all(b"through the bridge")?;
        let mut back = Vec::new();
        s.read_to_end(&mut back)?;
        // The server has finished sending; answer on the same connection.
        s.write_all(b"echo received")?;
        s.shutdown(std::net::Shutdown::Write)?;
        if !matches!(s.write(b"x"), Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe) {
            return Err(std::io::Error::other("write after local shutdown did not return EPIPE"));
        }
        Ok(back)
    });
    println!("abi64: a TCP echo through the network bridge {}", echo.as_ref().is_ok_and(|b| b == b"through the bridge"));
    if let Err(e) = &echo {
        println!("abi64: the echo failed: {e}");
    }
    println!("abi64 done");
}

/// A thread that never makes a system call takes a signal sent to it: the
/// Open Runtime stops it on its core and runs the handler (syscall.rs
/// `preempt`), as Linux does, rather than waiting for its next call.
fn spinner() {
    let before = HITS.load(Ordering::SeqCst);
    let t = std::thread::spawn(move || {
        while HITS.load(Ordering::SeqCst) == before {
            std::hint::spin_loop();
        }
    });
    std::thread::sleep(Duration::from_millis(20));
    unsafe { pthread_kill(t.as_pthread_t(), 10) };
    let start = Instant::now();
    while !t.is_finished() && start.elapsed() < Duration::from_secs(3) {
        std::thread::sleep(Duration::from_millis(5));
    }
    let took = start.elapsed().as_millis();
    println!("abi64: a thread spinning in user code took its signal {} ({} ms)", t.is_finished(), took);
}

/// select on an empty pipe ends with its time and leaves no descriptor in the
/// set; with a byte in the pipe it answers at once (runtime/open/select.rs).
fn selects() {
    let mut ends = [0i32; 2];
    unsafe { pipe(ends.as_mut_ptr()) };
    let ask = || {
        let (mut set, mut limit) = ([0u64; 16], [0i64, 50_000]); // fd_set, struct timeval
        set[ends[0] as usize / 64] = 1 << (ends[0] % 64);
        let start = Instant::now();
        let n = unsafe { select(ends[0] + 1, set.as_mut_ptr(), std::ptr::null_mut(), std::ptr::null_mut(), limit.as_mut_ptr()) };
        (n, set.iter().map(|w| w.count_ones()).sum::<u32>(), start.elapsed() >= Duration::from_millis(50))
    };
    let empty = ask();
    unsafe { write(ends[1], [1u8].as_ptr().cast(), 1) };
    let full = ask();
    println!("abi64: select waited for its time {}, then saw the byte {}", empty == (0, 0, true), (full.0, full.1) == (1, 1));
}

/// What programs expect of files. A pipe opened by the name of its
/// descriptor is the same pipe (runtime/open/paths.rs).
fn files() {
    let mut ends = [0i32; 2];
    unsafe { pipe(ends.as_mut_ptr()) };
    let name = |fd: i32| format!("/dev/fd/{fd}");
    let wrote = std::fs::OpenOptions::new().write(true).open(name(ends[1])).and_then(|mut f| f.write_all(b"through its name"));
    let mut got = [0u8; 16];
    let read = std::fs::File::open(name(ends[0])).and_then(|mut f| f.read_exact(&mut got));
    let says = std::fs::read_link(name(ends[0])).is_ok_and(|l| l.to_string_lossy().starts_with("pipe:["));
    println!("abi64: a pipe has a name {}", wrote.is_ok() && read.is_ok() && says && &got == b"through its name");
    // The umask counts, a mode and a time are kept, and nothing is said of a file that is not there.
    let mode = |p: &str| std::fs::metadata(p).map_or(0, |m| m.mode() & 0o7777);
    let old = unsafe { umask(0o077) };
    let made = std::fs::write("/tmp/abi64.mode", "").is_ok() && mode("/tmp/abi64.mode") == 0o600;
    unsafe { umask(old) };
    let then = std::fs::File::options().write(true).open("/tmp/abi64.mode").and_then(|f| f.set_modified(std::time::UNIX_EPOCH + Duration::from_secs(1000)));
    let set = std::fs::set_permissions("/tmp/abi64.mode", std::fs::Permissions::from_mode(0o741)).is_ok() && mode("/tmp/abi64.mode") == 0o741;
    let time = then.is_ok() && std::fs::metadata("/tmp/abi64.mode").is_ok_and(|m| m.mtime() == 1000);
    let none = std::fs::set_permissions("/tmp/abi64.none", std::fs::Permissions::from_mode(0o600)).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound);
    println!("abi64: modes made {made}, set {set}, a time {time}, a missing file refused {none}");
}

/// An open folder and an open text of /proc, read a while after the open.
fn read_late() {
    let _ = std::fs::remove_file("/tmp/abi64.new");
    let folder = unsafe { opendir(c"/tmp".as_ptr()) };
    let found = || loop {
        let entry = unsafe { readdir(folder) };
        if entry.is_null() {
            return false;
        }
        // struct dirent: d_name at 19.
        if unsafe { std::ffi::CStr::from_ptr(entry.add(19).cast()) } == c"abi64.new" {
            return true;
        }
    };
    let before = found();
    let _ = std::fs::write("/tmp/abi64.new", b"x");
    unsafe { rewinddir(folder) };
    let after = found();
    let seconds = |file: std::io::Result<std::fs::File>| -> f64 {
        let mut text = String::new();
        let _ = file.and_then(|mut f| f.read_to_string(&mut text));
        text.split(' ').next().and_then(|s| s.parse().ok()).unwrap_or(0.0)
    };
    let early = std::fs::File::open("/proc/uptime");
    std::thread::sleep(Duration::from_millis(300));
    let (late, now) = (seconds(early), seconds(std::fs::File::open("/proc/uptime")));
    println!("abi64: a folder read again shows a new file {}, an open text of /proc is as of now {}", !before && after, late > 0.0 && now - late < 0.2);
}

/// A thread waiting in a read that nothing will answer takes a signal sent to
/// it: the handler runs and the read ends with EINTR (syscall.rs `interrupt`).
/// A read of no bytes does not wait at all.
fn waiter() {
    let mut ends = [0i32; 2];
    let act = SigAction { flags: 0, ..handler(on_usr1 as *const () as usize) };
    unsafe {
        sigaction(10, &act, std::ptr::null_mut());
        pipe(ends.as_mut_ptr());
    }
    let from = ends[0];
    println!("abi64: a read of no bytes from an empty pipe returned {}", unsafe { read(from, [0u8; 1].as_mut_ptr().cast(), 0) });
    let before = HITS.load(Ordering::SeqCst);
    let t = std::thread::spawn(move || {
        let got = unsafe { read(from, [0u8; 1].as_mut_ptr().cast(), 1) };
        (got, std::io::Error::last_os_error().kind())
    });
    std::thread::sleep(Duration::from_millis(50));
    unsafe { pthread_kill(t.as_pthread_t(), 10) };
    let start = Instant::now();
    while !t.is_finished() && start.elapsed() < Duration::from_secs(3) {
        std::thread::sleep(Duration::from_millis(5));
    }
    let ended = t.is_finished() && t.join().is_ok_and(|r| r == (-1, std::io::ErrorKind::Interrupted));
    println!("abi64: a thread waiting in a read took its signal {} time and the read ended {}", HITS.load(Ordering::SeqCst) - before, ended);
}

/// The end of a child ends the read that waits for its output, and sends
/// SIGCHLD: the read has seen that end, and the handler has run.
fn end_of_output() {
    let act = SigAction { flags: 0, ..handler(on_usr1 as *const () as usize) };
    let before = HITS.load(Ordering::SeqCst);
    unsafe { sigaction(17, &act, std::ptr::null_mut()) };
    let child = Command::new("/proc/self/exe").arg("soon").stdout(Stdio::piped()).spawn();
    let got = child.map(|mut c| {
        let from = c.stdout.take().map_or(-1, |o| o.into_raw_fd());
        let got = unsafe { read(from, [0u8; 1].as_mut_ptr().cast(), 1) };
        (got, HITS.load(Ordering::SeqCst) - before, c.wait().is_ok())
    });
    unsafe { signal(17, 0) };
    println!("abi64: a child's end was the end of its output, and its SIGCHLD ran {}", got.is_ok_and(|g| g == (0, 1, true)));
}

/// What fx (github.com/vercel-labs/fx) does around a shell command, and
/// others like it: a session of its own, orphans kept (PR_SET_CHILD_SUBREAPER),
/// /proc to find what the command started, and one kill for the group.
fn supervise() -> ! {
    let me = std::process::id() as i32;
    let mut keeps = 0i32;
    let own = unsafe { setsid() == me && getsid(0) == me && getpgid(0) == me && prctl(36, 1usize) == 0 && prctl(37, &mut keeps as *mut i32) == 0 && keeps == 1 };
    let left = Command::new("/proc/self/exe").arg("leave").output();
    let orphan: i32 = left.ok().and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse().ok()).unwrap_or(0);
    // pid (name) state ppid group session
    let stat = std::fs::read_to_string(format!("/proc/{orphan}/stat")).unwrap_or_default();
    let fields: Vec<i32> = stat.rsplit(") ").next().unwrap_or("").split(' ').skip(1).take(3).filter_map(|f| f.parse().ok()).collect();
    let children = std::fs::read_to_string(format!("/proc/{me}/task/{me}/children")).unwrap_or_default();
    let found = fields == [me, me, me] && children.trim() == orphan.to_string();
    unsafe { signal(15, 1) }; // SIG_IGN: the signal is for the rest of the group
    let sent = unsafe { kill(-me, 15) };
    let mut status = 0;
    let reaped = unsafe { waitpid(orphan, &mut status, 0) } == orphan;
    println!("a supervisor leads its session {own}, found the orphan {found}, ended the group {}", sent == 0 && reaped && status == 15);
    std::process::exit(0);
}

/// A job: one thread that never makes a system call, one that writes a byte
/// every 5 ms. The threads of a stopped one run on no core (syscall.rs
/// `settle_stops`), and its timed waits are not answered.
fn stops() {
    const WUNTRACED: i32 = 2;
    const WCONTINUED: i32 = 8;
    let Ok(mut job) = Command::new("/proc/self/exe").arg("job").stdout(Stdio::piped()).process_group(0).spawn() else {
        return println!("abi64: no job");
    };
    let (pid, mut out) = (job.id() as i32, job.stdout.take().unwrap());
    // How many times the job wrote in the next 100 ms.
    let mut ticks = || {
        let mut b = [0u8; 256];
        let (mut n, end) = (0, Instant::now() + Duration::from_millis(100));
        while Instant::now() < end {
            let mut p = [out.as_raw_fd(), 1]; // struct pollfd { fd, events: POLLIN, revents }
            if unsafe { poll(p.as_mut_ptr(), 1, 10) } == 1 {
                n += out.read(&mut b).unwrap_or(0);
            }
        }
        n
    };
    let wait = |options: i32| {
        let mut status = -1;
        (unsafe { waitpid(pid, &mut status, options) } == pid).then_some(status)
    };
    let state = || std::fs::read_to_string(format!("/proc/{pid}/stat")).ok().and_then(|s| s.rsplit(") ").next()?.chars().next());
    // Its time in user code, in ticks (/proc/PID/stat's 14th field).
    let time = || {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
        stat.rsplit(") ").next().and_then(|s| s.split(' ').nth(11)?.parse::<u64>().ok()).unwrap_or(0)
    };
    let ran = ticks() > 0;
    unsafe { kill(-pid, 20) }; // SIGTSTP, as Ctrl-Z sends it
    let stopped = wait(WUNTRACED) == Some(20 << 8 | 0x7f) && state() == Some('T');
    ticks(); // what it wrote before the stop
    let used = time();
    let still = ticks() == 0;
    let stood = time() == used;
    unsafe { kill(-pid, 18) }; // SIGCONT, as fg and bg send it
    let went_on = wait(WCONTINUED) == Some(0xffff) && ticks() > 0;
    unsafe { kill(pid, 19) }; // SIGSTOP
    let again = wait(WUNTRACED) == Some(19 << 8 | 0x7f);
    let _ = job.kill();
    let ended = wait(WUNTRACED | WCONTINUED) == Some(9);
    println!("abi64: a job ran {ran}, stopped {stopped}, stood still {still}, went on {went_on}, ended while stopped {}", again && ended);
    println!("abi64: /proc gave the job time {}, none while it was stopped {stood}", used > 0);
    // An editor stops its job by kill(0, SIGTSTP), and with it the program that waits for it there.
    let Ok(job) = Command::new("/proc/self/exe").arg("starts-editor").process_group(0).spawn() else { return };
    let pid = job.id() as i32;
    let wait = |options: i32| {
        let mut status = -1;
        (unsafe { waitpid(pid, &mut status, options) } == pid).then_some(status)
    };
    let stopped = wait(WUNTRACED) == Some(20 << 8 | 0x7f);
    unsafe { kill(-pid, 18) };
    println!("abi64: an editor stopped its job {stopped}, and it went on {}", wait(0) == Some(6 << 8));
}

/// A terminal (runtime/open/pty.rs) and this program started in it as `what`:
/// what comes out at the master until it has ended. Each "> " there gets the
/// next `keys`.
fn in_a_terminal(what: &str, keys: [&[u8]; 2]) -> std::io::Result<String> {
    let mut master = std::fs::File::options().read(true).write(true).open("/dev/ptmx")?;
    let (unlock, mut number, size) = (0i32, 0i32, [24u16, 80, 0, 0]);
    unsafe {
        ioctl(master.as_raw_fd(), 0x4004_5431, &unlock); // TIOCSPTLCK
        ioctl(master.as_raw_fd(), 0x8004_5430u32 as i32, &mut number); // TIOCGPTN
        ioctl(master.as_raw_fd(), 0x5414, &size); // TIOCSWINSZ
    }
    let mut child = {
        // (This program's own hold on the slave ends with the block.)
        let slave = std::fs::File::options().read(true).write(true).custom_flags(0o400).open(format!("/dev/pts/{number}"))?; // O_NOCTTY
        Command::new("/proc/self/exe").arg(what).stdin(slave.try_clone()?).stdout(slave.try_clone()?).stderr(slave).spawn()?
    };
    let (mut said, mut buf) = (Vec::new(), [0u8; 256]);
    let mut keys = keys.into_iter();
    // (The end of a terminal is EIO.)
    while let Ok(n) = master.read(&mut buf) {
        said.extend(&buf[..n]);
        if said.ends_with(b"> ") {
            std::thread::sleep(Duration::from_millis(100)); // Until it waits in its read.
            master.write_all(keys.next().unwrap_or(b"\x04"))?;
        }
    }
    child.wait()?;
    Ok(String::from_utf8_lossy(&said).into_owned())
}
/// The program in it, in a session of its own: the terminal's size, the line
/// it reads, and what ends its next read.
fn typed() -> ! {
    let mut size = [0u16; 4];
    let act = SigAction { flags: 0, ..handler(on_usr1 as *const () as usize) };
    unsafe {
        sigaction(2, &act, std::ptr::null_mut());
        setsid();
        ioctl(0, 0x540e, 0); // TIOCSCTTY
        ioctl(0, 0x5413, &mut size); // TIOCGWINSZ
    }
    let mut line = String::new();
    print!("{}x{}> ", size[0], size[1]);
    let _ = std::io::stdout().flush();
    let _ = std::io::stdin().read_line(&mut line);
    print!("{line:?}> ");
    let _ = std::io::stdout().flush();
    let got = unsafe { read(0, [0u8; 1].as_mut_ptr().cast(), 1) };
    let why = std::io::Error::last_os_error().kind();
    println!("{got} {why:?} {}", HITS.load(Ordering::SeqCst));
    std::process::exit(0);
}
/// A shell in it, with a job that reads a line: from behind that stops it, and
/// in front ^Z does. Then it has its line.
fn shell() -> ! {
    unsafe {
        setsid();
        ioctl(0, 0x540e, 0); // TIOCSCTTY
        signal(22, 1); // SIGTTOU: SIG_IGN, to take the terminal back
    }
    let Ok(job) = Command::new("/proc/self/exe").arg("reader").process_group(0).spawn() else { std::process::exit(1) };
    let (job, me) = (job.id() as i32, std::process::id() as i32);
    let wait = || {
        let mut status = -1;
        unsafe { waitpid(job, &mut status, 2) }; // WUNTRACED
        status
    };
    let fg = || unsafe {
        ioctl(0, 0x5410, &job); // TIOCSPGRP
        kill(-job, 18);
        print!("> ");
        let _ = std::io::stdout().flush();
    };
    let behind = wait();
    fg();
    let typed = wait();
    let back = unsafe { ioctl(0, 0x5410, &me) };
    fg();
    println!("{behind:#x} {typed:#x} {back} {:#x}", wait());
    std::process::exit(0);
}

/// fork while another thread writes two words a megabyte apart, the first
/// then the second: in every child the second is the first or one behind.
/// A copy taken while the writer ran would show them from different moments.
fn fork_while_writing() {
    const SPAN: usize = 4 << 20;
    let region = unsafe { mmap(0, SPAN, 3, 0x22, -1, 0) };
    // Every page resident, so the copy takes a while between the two words.
    for at in (0..SPAN).step_by(4096) {
        unsafe { std::ptr::write_volatile((region + at) as *mut u8, 1) };
    }
    let (a, b) = (region as u64, (region + (SPAN - 4096)) as u64);
    static STOP: AtomicBool = AtomicBool::new(false);
    let writer = std::thread::spawn(move || {
        let (a, b) = (a as *mut u64, b as *mut u64);
        let mut n = 0u64;
        while !STOP.load(Ordering::Relaxed) {
            n += 1;
            unsafe {
                std::ptr::write_volatile(a, n);
                std::ptr::write_volatile(b, n);
            }
        }
    });
    std::thread::sleep(Duration::from_millis(20));
    let mut same = 0;
    for _ in 0..5 {
        let pid = unsafe { fork() };
        if pid == 0 {
            let (x, y) = unsafe { (std::ptr::read_volatile(a as *const u64), std::ptr::read_volatile(b as *const u64)) };
            unsafe { _exit(if x == y || x == y + 1 { 0 } else { 1 }) };
        }
        let mut status = -1;
        if pid > 0 && unsafe { waitpid(pid, &mut status, 0) } == pid && status == 0 {
            same += 1;
        }
    }
    STOP.store(true, Ordering::Relaxed);
    let _ = writer.join();
    println!("abi64: fork while another thread writes: {} of 5 children saw one instant", same);
}

/// Another app's fsync is with Storage: this app's calls are answered
/// meanwhile, not after it (data.rs `fsync`, Wait::Sync).
fn sync_beside() {
    let _ = std::fs::write("/tmp/abi64-probe", b"x");
    let child = Command::new("/apps/abi64").arg("syncer").stdout(Stdio::piped()).spawn();
    let start = Instant::now();
    let mut slowest = Duration::ZERO;
    // Calls one after the other from before its fsync until it has ended.
    let out = match child {
        Ok(mut c) => {
            loop {
                // Both calls of a round are timed: either may be the one held.
                let t = Instant::now();
                let ended = c.try_wait().ok().flatten().is_some();
                let _ = std::fs::metadata("/tmp/abi64-probe");
                slowest = slowest.max(t.elapsed());
                if ended || start.elapsed() > Duration::from_secs(20) {
                    break;
                }
            }
            c.wait_with_output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
        }
        Err(_) => String::new(),
    };
    let mut words = out.split_whitespace();
    let synced = words.next() == Some("true");
    let took_us: u128 = words.next().and_then(|w| w.parse().ok()).unwrap_or(0);
    let slowest_us = slowest.as_micros();
    // Its fsync took long enough to tell, and no call of this app waited half of it.
    let ok = synced && took_us >= 20_000 && slowest_us * 2 < took_us;
    println!("abi64: another app's fsync took {} ms, this app's slowest call {} ms meanwhile: answered beside it {}", took_us / 1000, slowest_us / 1000, ok);
    if !synced {
        println!("abi64: the other app's fsync said {:?}", out);
    }
}
