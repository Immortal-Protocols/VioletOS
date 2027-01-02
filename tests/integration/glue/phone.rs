//! One phone: the shipped runtime (glue/runtime.rs) booted over the fake
//! kernel, with the shipped services this crate builds behind its links.
use super::{fixed_bytes, from_rt, rt, sel4, to_rt, Fault};
use crate::kernel::{self, serial};
use crate::world::Image;
use std::cell::RefCell;
use std::rc::Rc;

/// The process manager (system/procmgr/server.rs), as scenarios/procmgr.rs joins it.
struct Manager {
    server: crate::open::server::Server,
    window: Vec<u8>,
    status: Vec<u32>,
}
struct ManagerWire(Rc<RefCell<Manager>>);
impl rt::memory::Link for ManagerWire {
    fn raw(&mut self, m: open_runtime::protocol::Message) -> open_runtime::protocol::Message {
        use crate::open::proto::{answer, with_words, BOOT, IMAGE, SEAL};
        let mut p = self.0.borrow_mut();
        let Manager { server, window, status } = &mut *p;
        let m = from_rt(m);
        // The three its process answers before its server (system/procmgr/
        // process.rs `run`): the pool is cut already here, the runtime's
        // heap is the host's, and the image is not unpacked.
        let r = match m.op {
            BOOT => with_words(crate::protocol::Message::new(0, 0, rt::MAX_APPS as u32), &[0, POOL_PAGES as u64, POOL_PAGES as u64]),
            IMAGE => answer(Err(crate::open::errno::ENOMEM)),
            SEAL => answer(Ok(())),
            op => {
                // The kernel empties the runtime's slots for an ended app's
                // threads when the manager destroys them; the runtime uses
                // a slot again only after that.
                if op == crate::open::proto::THREAD {
                    let w = crate::open::proto::words(&m);
                    kernel::sys::HW.with(|h| {
                        let mut h = h.borrow_mut();
                        h.runtime_caps.remove(&(crate::open::server::SYSTEM, w[0] as u32));
                        h.runtime_caps.remove(&(crate::open::server::SYSTEM, w[1] as u32));
                    });
                }
                server.handle(crate::open::server::SYSTEM, &m, window)
            }
        };
        server.status(status);
        to_rt(r)
    }
    fn window(&mut self) -> &mut [u8] {
        let p = unsafe { &mut *self.0.as_ptr() };
        &mut p.window
    }
    fn status(&self, word: usize) -> u32 {
        self.0.borrow().status[word]
    }
}

/// The file bridge (services/files/server.rs), as filebridge/mod.rs joins it.
struct FilesWire(Rc<RefCell<crate::filebridge::Bridge>>);
impl rt::data::Link for FilesWire {
    fn raw(&mut self, m: open_runtime::protocol::Message) -> open_runtime::protocol::Message {
        let mut b = self.0.borrow_mut();
        let crate::filebridge::Bridge { server, window, seen, .. } = &mut *b;
        seen.push(m.op);
        to_rt(server.handle(&from_rt(m), window))
    }
    fn window(&mut self) -> &mut [u8] {
        let b = unsafe { &mut *self.0.as_ptr() };
        &mut b.window
    }
}

/// The network bridge (services/net/server.rs), as netbridge.rs joins it.
struct NetWire(Rc<RefCell<crate::netbridge::Bridge>>);
impl rt::net::Link for NetWire {
    fn raw(&mut self, m: open_runtime::protocol::Message) -> open_runtime::protocol::Message {
        let mut b = self.0.borrow_mut();
        let crate::netbridge::Bridge { server, window, .. } = &mut *b;
        to_rt(server.handle(&from_rt(m), window))
    }
    fn window(&mut self) -> &mut [u8] {
        let b = unsafe { &mut *self.0.as_ptr() };
        &mut b.window
    }
}

/// The Bluetooth service (services/bluetooth/server.rs), as btservice.rs joins it.
struct BtWire(Rc<RefCell<crate::btservice::Svc>>);
impl rt::btremote::Link for BtWire {
    fn raw(&mut self, m: open_runtime::protocol::Message) -> open_runtime::protocol::Message {
        let mut s = self.0.borrow_mut();
        let crate::btservice::Svc { server, window, .. } = &mut *s;
        to_rt(server.handle(&from_rt(m), window))
    }
    fn window(&mut self) -> &mut [u8] {
        let s = unsafe { &mut *self.0.as_ptr() };
        &mut s.window
    }
}

/// AArch64 Linux's numbers for the calls the tests here make.
pub mod nr {
    pub const OPENAT: u64 = 56;
    pub const CLOSE: u64 = 57;
    pub const READ: u64 = 63;
    pub const WRITE: u64 = 64;
    pub const GETCWD: u64 = 17;
    pub const FCNTL: u64 = 25;
    pub const CHDIR: u64 = 49;
    pub const EXIT_GROUP: u64 = 94;
    pub const KILL: u64 = 129;
    pub const EXECVE: u64 = 221;
    pub const GETPID: u64 = 172;
    pub const SOCKET: u64 = 198;
    pub const BIND: u64 = 200;
    pub const LISTEN: u64 = 201;
    pub const CONNECT: u64 = 203;
    pub const MMAP: u64 = 222;
}
pub const AT_FDCWD: u64 = -100i64 as u64;
pub const ENOENT: i64 = -2;
pub const EPERM: i64 = -1;
pub const EBADF: i64 = -9;
pub const ECONNREFUSED: i64 = -111;

/// Pool pages of a host phone: 64 MiB.
const POOL_PAGES: usize = kernel::pool::MOST;

pub struct Phone {
    pub rt: &'static mut rt::Runtime,
    busy_since: u64,
    /// Who Runtime says is in front (protocol.rs OPEN_APPS: the open apps).
    pub focus: Rc<std::cell::Cell<u32>>,
}

impl Phone {
    /// Boot the shipped runtime on `image`: everything `run` does before
    /// its loop, with an empty /data on a fresh disk.
    pub fn boot(image: Image) -> Phone {
        assert!(std::env::var_os("VIOLET_GLUE_CHILD").is_some(), "a Phone boots in a process of its own: own_process!");
        super::watch_for_bad_addresses();
        kernel::reset();
        crate::display::start();
        rt::policy::port::restart();
        // The slots the supervisor leaves empty on this phone: no GPU
        // service, no hot-swap window, no timer.
        sel4(|s| s.empty = vec![rt::sys::SLOT_GPU, rt::sys::SLOT_HOTSWAP, rt::sys::SLOT_TIMER, rt::sys::SLOT_WAKE]);
        // The /apps image, where the supervisor maps it.
        let cpio = image.cpio();
        fixed_bytes(rt::sys::INITFS, cpio.len()).copy_from_slice(cpio);
        // The process manager, with the pool and kernel memory for every slot.
        *crate::open::procmgr::ledger() = crate::open::procmgr::frames::Frames::new(0, u32::MAX);
        let mut pool = crate::open::pool::Pool::new();
        pool.grow(POOL_PAGES - kernel::pool::PAGES);
        let slices: Vec<u32> = (0..rt::MAX_APPS as u32).map(|j| 501 + j).collect();
        let server = crate::open::server::Server::new(crate::open::pool::Kernel::new(), pool, slices, POOL_PAGES);
        let manager = Rc::new(RefCell::new(Manager { server, window: vec![0; crate::open::proto::WINDOW], status: vec![0; crate::open::proto::ST_WORDS] }));
        {
            let mut p = manager.borrow_mut();
            let Manager { server, status, .. } = &mut *p;
            server.status(status);
        }
        rt::memory::host::set(Box::new(ManagerWire(manager)));
        // Storage on a fresh disk, and the file bridge in front of it.
        crate::storage::start(crate::testdisk::TestDisk::new(crate::storage::SECTORS), crate::storage::mount::Root::Given(crate::storage::root_key()));
        let files = Rc::new(RefCell::new(crate::filebridge::Bridge {
            server: crate::filebridge::bridge::server::Server::new(1),
            window: vec![0; crate::filebridge::bridge::proto::WINDOW],
            fault_next: false,
            fault_op: None,
            seen: Vec::new(),
        }));
        rt::data::host::set(Box::new(FilesWire(files)));
        // The network bridge with a Radio online, and the Bluetooth service.
        let net = crate::netbridge::bridge(1, 16);
        rt::net::host::set(Box::new(NetWire(net)));
        // Runtime (the built-in process that has the screen's focus and the
        // lanes to the other services): the open apps are in front, and it
        // has no service to lend. Each request gets a ticket, as there.
        let focus = Rc::new(std::cell::Cell::new(crate::protocol::OPEN_APPS));
        let f = focus.clone();
        crate::world::serve_through_runtime(move |m| {
            use crate::protocol::*;
            match (m.op, m.key) {
                (GET, FOCUS) => Message::result(f.get()),
                (GET, INVENTORY) => Message::result(0),
                _ => Message::error(DENIED),
            }
        });
        let bt = crate::btservice::service(crate::bluetooth::Air::new(), true);
        rt::btremote::host::set(Box::new(BtWire(bt)));
        Phone { rt: rt::start(), busy_since: 0, focus }
    }
    /// One pass of the serve loop (mod.rs `pass`).
    pub fn pass(&mut self) {
        self.rt.pass(&mut self.busy_since);
    }
    /// The runtime's log so far, and every service's.
    pub fn log(&self) -> String {
        serial::text()
    }
    /// The app in slot `i` makes AArch64 system call `nr` from its first
    /// thread: the fault the kernel would deliver, one pass of the loop,
    /// and x0 of the reply. None: the runtime has not answered yet (the
    /// thread waits in the call).
    pub fn call(&mut self, i: usize, nr: u64, args: [u64; 6]) -> Option<i64> {
        let mut mrs = [0u64; 16];
        mrs[..6].copy_from_slice(&args);
        mrs[rt::sys::MR_FAULT_IP] = 0x40_0000;
        mrs[rt::sys::MR_SYSCALL] = nr;
        let badge = rt::sender::fault_badge(i, 0) as u64;
        sel4(|s| s.replies.clear());
        self.fault(Fault { badge, label: rt::sys::FAULT_UNKNOWN_SYSCALL, length: 13, mrs });
        self.pass();
        sel4(|s| s.replies.pop()).map(|r| r[0] as i64)
    }
    /// Start the program at `path`, as a tap on Home does (mod.rs `launch`).
    pub fn start(&mut self, path: &str) -> usize {
        self.rt.launch(path, &[], None).unwrap_or_else(|e| panic!("{path} starts: {e}\n{}", self.log()))
    }
    /// A page of the app's own memory for a test's arguments: its mmap.
    pub fn scratch(&mut self, i: usize) -> u64 {
        const MAP_PRIVATE_ANON: u64 = 0x22;
        let va = self.call(i, nr::MMAP, [0, 4096, 3, MAP_PRIVATE_ANON, u64::MAX, 0]).expect("mmap answers");
        assert!(va > 0, "mmap: {va}");
        va as u64
    }
    /// Bytes into and out of the app's memory, as the process manager has it.
    pub fn poke(&mut self, i: usize, va: u64, data: &[u8]) {
        let app = self.rt.apps[i].as_mut().expect("the app runs");
        assert!(app.space.write(&mut self.rt.k, &mut self.rt.pool, va as _, data), "app memory at {va:#x}");
    }
    pub fn peek(&mut self, i: usize, va: u64, len: usize) -> Vec<u8> {
        let mut out = vec![0; len];
        let app = self.rt.apps[i].as_mut().expect("the app runs");
        assert!(app.space.read(&mut self.rt.k, &mut self.rt.pool, va as _, &mut out), "app memory at {va:#x}");
        out
    }
    /// openat(AT_FDCWD, path, flags): the descriptor, or the error.
    pub fn open(&mut self, i: usize, path: &str, flags: u64) -> i64 {
        let at = self.scratch(i);
        self.poke(i, at, format!("{path}\0").as_bytes());
        self.call(i, nr::OPENAT, [AT_FDCWD, at, flags, 0, 0, 0]).expect("openat answers")
    }
    /// execve(path, [path], []) by app `i`: None once the new program runs.
    pub fn exec(&mut self, i: usize, path: &str) -> Option<i64> {
        let at = self.scratch(i);
        let mut page = format!("{path}\0").into_bytes();
        page.resize(64, 0);
        page.extend_from_slice(&at.to_le_bytes()); // argv[0]
        page.extend_from_slice(&[0; 16]); // argv's end, and the empty envp
        self.poke(i, at, &page);
        self.call(i, nr::EXECVE, [at, at + 64, at + 72, 0, 0, 0])
    }
    /// Is descriptor `fd` of app `i` open (fcntl F_GETFD)?
    pub fn holds(&mut self, i: usize, fd: i64) -> bool {
        self.call(i, nr::FCNTL, [fd as u64, 1, 0, 0, 0, 0]).expect("fcntl answers") != EBADF
    }
    pub fn owner(&self, i: usize) -> String {
        self.rt.apps[i].as_ref().expect("the app runs").owner.clone()
    }
    pub fn pid(&mut self, i: usize) -> i64 {
        self.call(i, nr::GETPID, [0; 6]).expect("getpid answers")
    }
    /// A TCP socket of app `i`, and the call `nr` (bind or connect) on it
    /// with 127.0.0.1 and `port`.
    pub fn tcp(&mut self, i: usize) -> u64 {
        let fd = self.call(i, nr::SOCKET, [2, 1, 0, 0, 0, 0]).expect("socket answers");
        assert!(fd >= 0, "socket: {fd}\n{}", self.log());
        fd as u64
    }
    pub fn at_loopback(&mut self, i: usize, nr: u64, fd: u64, port: u16) -> i64 {
        let at = self.scratch(i);
        let mut name = [0u8; 16];
        name[0] = 2;
        name[2..4].copy_from_slice(&port.to_be_bytes());
        name[4..8].copy_from_slice(&[127, 0, 0, 1]);
        self.poke(i, at, &name);
        self.call(i, nr, [fd, at, 16, 0, 0, 0]).expect("the call answers")
    }
    /// A fault for the runtime's endpoint: served on the next pass.
    pub fn fault(&mut self, f: Fault) {
        sel4(|s| s.faults.push_back(f));
    }
}

crate::own_process!(the_shipped_runtime_boots_on_a_host, {
    let p = Phone::boot(Image::new());
    let mut p = p;
    for _ in 0..20 {
        p.pass();
    }
    let log = p.log();
    println!("{log}");
    assert!(log.contains("ready:"), "{log}");
    assert!(log.contains("started /apps/home as pid 100"), "{log}");
    // Home's getpid (AArch64 call 172), through the shipped dispatch.
    let home = p.rt.home.expect("Home runs");
    assert_eq!(p.call(home, 172, [0; 6]), Some(100));
});

// Decision 5a, in the shipped open: an app reads its own program and no
// other app's; the image's Home reads every one.
crate::own_process!(an_app_opens_its_own_program_and_no_other_apps, {
    let mut p = Phone::boot(Image::new().app("notes", "").app("spy", ""));
    for _ in 0..4 {
        p.pass();
    }
    let spy = p.start("/apps/spy");
    assert!(p.open(spy, "/apps/spy", 0) >= 0, "its own program\n{}", p.log());
    assert_eq!(p.open(spy, "/apps/notes", 0), ENOENT);
    assert_eq!(p.open(spy, "/apps/home", 0), ENOENT);
    let home = p.rt.home.expect("Home runs");
    assert!(p.open(home, "/apps/notes", 0) >= 0, "Home reads every app's program\n{}", p.log());
});

// Decision 1's gate, in the shipped kill: an app signals itself and what
// it started, and no other app.
crate::own_process!(an_app_signals_no_other_app, {
    let mut p = Phone::boot(Image::new().app("notes", "").app("spy", ""));
    for _ in 0..4 {
        p.pass();
    }
    let (notes, spy) = (p.start("/apps/notes"), p.start("/apps/spy"));
    let (theirs, mine) = (p.pid(notes) as u64, p.pid(spy) as u64);
    assert_ne!(theirs, mine);
    assert_eq!(p.call(spy, nr::KILL, [mine, 0, 0, 0, 0, 0]), Some(0));
    assert_eq!(p.call(spy, nr::KILL, [theirs, 9, 0, 0, 0, 0]), Some(EPERM));
    assert_eq!(p.call(spy, nr::KILL, [100, 9, 0, 0, 0, 0]), Some(EPERM), "Home");
    assert_eq!(p.pid(notes) as u64, theirs, "it still runs");
});

// Decision 3, in the shipped sockets: an app's loopback listener takes its
// own connections and no other app's, unless its manifest serves apps.
// (A phone this small runs Home and two more apps at once.)
fn listens(p: &mut Phone, app: usize, port: u16) {
    let fd = p.tcp(app);
    assert_eq!(p.at_loopback(app, nr::BIND, fd, port), 0, "{}", p.log());
    assert_eq!(p.call(app, nr::LISTEN, [fd, 4, 0, 0, 0, 0]), Some(0));
}
fn connects(p: &mut Phone, app: usize, port: u16) -> i64 {
    let fd = p.tcp(app);
    p.at_loopback(app, nr::CONNECT, fd, port)
}
crate::own_process!(loopback_stays_inside_an_app, {
    let mut p = Phone::boot(Image::new().app("notes", "caps: net\n").app("spy", "caps: net\n"));
    for _ in 0..4 {
        p.pass();
    }
    let (notes, spy) = (p.start("/apps/notes"), p.start("/apps/spy"));
    listens(&mut p, notes, 8080);
    assert_eq!(connects(&mut p, spy, 8080), ECONNREFUSED);
    assert_eq!(connects(&mut p, notes, 8080), 0, "its own listener\n{}", p.log());
});
crate::own_process!(loopback_reaches_a_system_app_that_serves_apps, {
    let mut p = Phone::boot(Image::new().app("hub", "caps: net\nserve: apps\n").app("spy", "caps: net\n"));
    for _ in 0..4 {
        p.pass();
    }
    let (hub, spy) = (p.start("/apps/hub"), p.start("/apps/spy"));
    listens(&mut p, hub, 8081);
    assert_eq!(connects(&mut p, spy, 8081), 0, "{}", p.log());
});

// Decision 2, in the shipped execve: what an app opened stays open in a
// program of the same app, and only 0, 1 and 2 when the owner changes.
crate::own_process!(execve_into_another_app_keeps_only_0_1_and_2, {
    let mut p = Phone::boot(Image::new().app("notes", "").app("tool", ""));
    for _ in 0..4 {
        p.pass();
    }
    // Inside one app: as on Linux.
    let notes = p.start("/apps/notes");
    let fd = p.open(notes, "/apps/notes", 0);
    assert!(fd >= 3, "{fd}");
    assert_eq!(p.exec(notes, "/apps/notes"), None, "{}", p.log());
    assert_eq!(p.owner(notes), "notes");
    assert!(p.holds(notes, fd), "its own descriptor stays\n{}", p.log());
    // A core app running another app's program: the owner changes.
    let home = p.rt.home.expect("Home runs");
    let fd = p.open(home, "/apps/notes", 0);
    assert!(fd >= 3, "{fd}");
    assert_eq!(p.exec(home, "/apps/tool"), None, "{}", p.log());
    assert_eq!(p.owner(home), "tool");
    assert!(!p.holds(home, fd), "Home's descriptor is not the tool's");
    for std in 0..3 {
        assert!(p.holds(home, std), "{std}");
    }
});

// Decisions 5b and 6a, in the shipped open, chdir, getcwd and exit: an
// app's /tmp is its own, is called /tmp, and ends with its last process.
crate::own_process!(an_app_has_its_own_tmp_until_it_ends, {
    const O_CREAT_WRONLY: u64 = 0o101;
    let mut p = Phone::boot(Image::new().app("notes", "").app("spy", ""));
    for _ in 0..4 {
        p.pass();
    }
    let (notes, spy) = (p.start("/apps/notes"), p.start("/apps/spy"));
    assert!(p.open(notes, "/tmp/draft", O_CREAT_WRONLY) >= 0, "{}", p.log());
    assert!(p.open(notes, "/tmp/draft", 0) >= 0);
    for path in ["/tmp/draft", "/tmp/.own/notes/draft", "/tmp/.own", "/tmp/../tmp/.own/notes/draft"] {
        assert_eq!(p.open(spy, path, 0), ENOENT, "{path}");
    }
    // The same name is another file for the other app.
    assert!(p.open(spy, "/tmp/draft", O_CREAT_WRONLY) >= 0);
    assert!(p.rt.fs.local().stat("/tmp/.own/notes/draft").is_some() && p.rt.fs.local().stat("/tmp/.own/spy/draft").is_some());
    // Its working directory there is called /tmp, and ".." leaves it for "/".
    let at = p.scratch(notes);
    p.poke(notes, at, b"/tmp\0");
    assert_eq!(p.call(notes, nr::CHDIR, [at, 0, 0, 0, 0, 0]), Some(0));
    assert_eq!(p.call(notes, nr::GETCWD, [at, 64, 0, 0, 0, 0]), Some(5));
    assert_eq!(p.peek(notes, at, 5), b"/tmp\0");
    assert!(p.open(notes, "draft", 0) >= 0);
    assert!(p.open(notes, "../apps/notes", 0) >= 0, "{}", p.log());
    // It ends: its /tmp goes, the other app's stays.
    assert_eq!(p.call(notes, nr::EXIT_GROUP, [0; 6]), None);
    assert!(p.rt.apps[notes].is_none(), "{}", p.log());
    assert!(p.rt.fs.local().stat("/tmp/.own/notes/draft").is_none() && !p.rt.fs.local().is_dir("/tmp/.own/notes"));
    assert!(p.rt.fs.local().stat("/tmp/.own/spy/draft").is_some());
});
