//! The network bridge (component 28): open apps' sockets and the phone's
//! resolver, outside the Open Runtime. See README.md beside this file.
//!
//! One thread, one endpoint, which only the Open Runtime holds. The
//! supervisor maps this process the pages Radio serves open apps' sockets
//! through (on QEMU the emulator's host relay: "NET2", runtime/open/net.rs)
//! at 0x0940_0000, a 64 KiB window shared with the Open Runtime and 128 KiB
//! of private heap, and gives it no other capability. server.rs answers.
#[path = "../../runtime/open/heap.rs"]
pub mod heap;
#[path = "../../runtime/open/slots.rs"]
pub mod slots;
#[path = "../../runtime/open/names.rs"]
pub mod names;
#[path = "../../runtime/open/loopback.rs"]
pub mod loopback;
#[path = "../../runtime/open/net.rs"]
pub mod net;
#[path = "proto.rs"]
pub mod proto;
#[path = "server.rs"]
pub mod server;
pub use crate::protocol::Message;

/// Apps the Open Runtime can run at once (runtime/open/mod.rs MAX_APPS):
/// every one keeps its floor of slots (slots.rs).
pub const MAX_APPS: usize = 12;
/// The Open Runtime's badge on this endpoint (supervisor.c OPEN_RUNTIME_BADGE).
const OPEN_RUNTIME: u32 = 9;
/// Capability slot of the endpoint (supervisor.c `grant`, server side).
const SLOT_SERVER: u32 = 1;
/// supervisor.c NET_HEAP, NET_HEAP_BYTES, NET_WINDOW.
const HEAP: usize = 0x0280_0000;
const HEAP_BYTES: usize = 0x2_0000;
const WINDOW_VA: usize = 0x0930_0000;

pub mod sys {
    /// Nanoseconds from the generic timer's virtual counter (a closed
    /// socket's linger deadline, net.rs).
    pub fn now_ns() -> u64 {
        let (c, hz): (u64, u64);
        unsafe {
            core::arch::asm!("isb", "mrs {t}, cntvct_el0", t = out(reg) c, options(nomem, nostack, preserves_flags));
            core::arch::asm!("mrs {f}, cntfrq_el0", f = out(reg) hz, options(nomem, nostack, preserves_flags));
        }
        let hz = (hz & 0xffff_ffff).max(1);
        (c / hz) * 1_000_000_000 + (c % hz) * 1_000_000_000 / hz
    }
}

fn window() -> &'static mut [u8] {
    unsafe { core::slice::from_raw_parts_mut(WINDOW_VA as *mut u8, proto::WINDOW) }
}

pub fn run() -> ! {
    unsafe { heap::HEAP.add(HEAP, HEAP_BYTES) };
    let mut server = server::Server::new();
    loop {
        let (badge, m) = Message::receive(SLOT_SERVER);
        if badge != OPEN_RUNTIME {
            continue;
        }
        server.handle(&m, window()).reply();
    }
}
