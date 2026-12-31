//! The file bridge (component 29): open apps' /data and its write-back to
//! Storage, outside the Open Runtime. See README.md beside this file.
//!
//! One thread, one endpoint, which only the Open Runtime holds. The
//! supervisor maps this process Storage's 64 KiB window (the one the Open
//! Runtime had), a 64 KiB window shared with the Open Runtime, and a
//! Runtime endpoint under its own badge, which Runtime serves APPSTORE
//! requests (Storage's lane) on and nothing else; the process manager maps
//! its heap (pages.rs FILES_HEAP_PAGES) at the Open Runtime's first request.
//! Its own thread, to step below Storage's lane while it waits for it. No
//! other capability. server.rs answers.
#[path = "../../runtime/open/heap.rs"]
pub mod heap;
#[path = "../../runtime/open/vma.rs"]
pub mod vma;
#[path = "../../runtime/open/fs.rs"]
pub mod fs;
#[path = "../../runtime/open/fileops.rs"]
pub mod fileops;
#[path = "../../runtime/open/data.rs"]
pub mod data;
/// The policy's path rule, as the Sentinel decides it.
#[path = "../../system/sentinel/common.rs"]
pub mod common;
#[path = "../../system/sentinel/decide.rs"]
pub mod decide;
#[path = "proto.rs"]
pub mod proto;
#[path = "server.rs"]
pub mod server;
pub use crate::protocol::Message;

/// data.rs's sync calls name their app; the server checked it already.
pub type Who = ();

/// The errors fs.rs and data.rs name (runtime/open/syscall.rs).
pub mod syscall {
    pub const ENOENT: i32 = -2;
    pub const EIO: i32 = -5;
    pub const EEXIST: i32 = -17;
    pub const ENOTDIR: i32 = -20;
    pub const EISDIR: i32 = -21;
    pub const ENOTEMPTY: i32 = -39;
}

/// What data.rs reaches: Runtime's endpoint and Storage's window here.
pub mod sys {
    /// supervisor.c FILES_SLOT_RUNTIME.
    pub const SLOT_RUNTIME: u32 = 2;
    /// supervisor.c FILES_STORAGE_WINDOW.
    pub const STORAGE_WINDOW: usize = 0x0931_0000;
    extern "C" {
        /// transport.c: this thread's priority (its TCB is slot 12, supervisor.c FILES_SLOT_TCB).
        fn set_own_priority(priority: u32) -> i32;
    }
    /// The Open Runtime's priority, which the bridge serves it at (supervisor.c OPEN_EVENT_PRIORITY).
    const SERVING: u32 = 150;
    /// Same priority as Storage and Runtime's lanes (100), so round-robin
    /// lets Storage run without starving this thread behind polling services
    /// (such as USB Diagnostics at 100).
    const WAITING: u32 = 100;
    /// While Runtime's Storage lane works on a request this thread waits for.
    /// For so many microseconds (data.rs `patience`).
    pub fn pause_us(us: u32) {
        unsafe {
            set_own_priority(WAITING);
            crate::protocol::delay_us(us);
            set_own_priority(SERVING);
        }
    }
}

/// A log line: kept for the Open Runtime, which writes it to its log after
/// an error answer (server.rs `note`, proto.rs `NOTES`).
#[macro_export]
macro_rules! log {
    ($($arg:tt)*) => {{
        $crate::process::server::note(format_args!($($arg)*));
    }};
}

/// The Open Runtime's badge on this endpoint (supervisor.c OPEN_RUNTIME_BADGE).
const OPEN_RUNTIME: u32 = 9;
/// Capability slot of the endpoint (supervisor.c `grant`, server side).
const SLOT_SERVER: u32 = 1;
/// supervisor.c FILES_WINDOW.
const WINDOW_VA: usize = 0x0930_0000;

/// Starts of this thread: the supervisor starts it again at its entry after
/// a fault (supervisor.c `files_warm_restart`), with memory as the fault left it.
static STARTS: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
/// The heap's pages are there: the process manager maps them when the Open
/// Runtime first asks it (its BOOT), before the runtime's first request here.
static HEAP_READY: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

fn window() -> &'static mut [u8] {
    unsafe { core::slice::from_raw_parts_mut(WINDOW_VA as *mut u8, proto::WINDOW) }
}
fn heap() {
    unsafe {
        heap::HEAP.reset();
        heap::HEAP.add(pages::FILES_HEAP_VA, pages::FILES_HEAP_PAGES * pages::PAGE);
    }
}
/// Where the process manager maps the heap (the 4 KiB pages every build uses).
#[path = "../../runtime/open/pages.rs"]
#[allow(dead_code)]
mod pages;
/// What pages.rs names beside it.
#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Object {
    SmallPage,
    LargePage,
}

pub fn run() -> ! {
    use core::sync::atomic::Ordering::Relaxed;
    let starts = STARTS.fetch_add(1, Relaxed) + 1;
    let mut server = None;
    if starts > 1 {
        // After a fault the heap starts afresh and /data with it (what was
        // on the lost stack and the heap is gone): the Open Runtime reads
        // /data in again when it sees the new start. The request being
        // served when it faulted is answered EIO first (the Open Runtime is
        // waiting in that call), before any request to Runtime here.
        server::after_fault(starts).reply();
        if HEAP_READY.load(Relaxed) {
            heap();
            data::after_fault();
            server = Some(server::Server::new(starts));
        }
    }
    loop {
        let (badge, m) = Message::receive(SLOT_SERVER);
        // Measurement images (docs/open-runtime-instances.md): runtime c > 0
        // calls with badge 0x100 + c and has a window of its own. It shares
        // runtime 0's /data: its LOAD reads nothing again and closes nothing.
        #[cfg(measure_rt)]
        if badge > 0x100 && badge < 0x110 {
            let c = (badge - 0x100) as usize;
            let w = unsafe { core::slice::from_raw_parts_mut((0x0c00_0000 + c * 0x2_0000) as *mut u8, proto::WINDOW) };
            let r = match server.as_mut() {
                Some(_) if m.op == proto::LOAD => {
                    let mut r = Message::default();
                    r.op = 0;
                    r
                }
                Some(s) => s.handle(&m, w),
                None => Message::error(5),
            };
            r.reply();
            continue;
        }
        if badge != OPEN_RUNTIME {
            continue;
        }
        if !HEAP_READY.swap(true, Relaxed) {
            heap();
        }
        let s = server.get_or_insert_with(|| server::Server::new(starts));
        s.handle(&m, window()).reply();
    }
}
