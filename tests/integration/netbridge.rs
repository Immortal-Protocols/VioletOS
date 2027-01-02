//! The network bridge (component 28, services/net) and the Open Runtime's
//! side of it (runtime/open/netlink.rs), both shipped and unchanged, joined
//! by an in-memory link, over the socket pages net.rs serves (net.rs
//! `host`: a buffer per test thread) with a stand-in Radio on the other
//! side of them.
pub use crate::protocol::Message;

/// runtime/open/mod.rs MAX_APPS (services/net/process.rs keeps the same).
pub const MAX_APPS: usize = 12;
pub mod sys {
    pub fn now_ns() -> u64 {
        crate::kernel::clock::now_ns()
    }
}

#[path = "../../runtime/open/slots.rs"]
pub mod slots;
#[path = "../../runtime/open/names.rs"]
pub mod names;
#[path = "../../runtime/open/loopback.rs"]
pub mod loopback;
/// The bridge: net.rs over the pages, and its requests.
#[path = "../../runtime/open/net.rs"]
pub mod net;
#[path = "../../services/net/proto.rs"]
pub mod proto;
#[path = "../../services/net/server.rs"]
pub mod server;
/// The requests netlink.rs may send: the shipped table (runtime/open/services.rs).
pub use crate::open::services;
/// The Open Runtime's side.
#[path = "../../runtime/open/netlink.rs"]
pub mod netlink;

use std::cell::RefCell;
use std::rc::Rc;

pub struct Bridge {
    pub server: server::Server,
    pub window: Vec<u8>,
    /// The next request faults the bridge: as the supervisor and
    /// services/net/process.rs do then, a fresh server (heap and resolver;
    /// net.rs's slot table is static and stays) answers it with EIO.
    pub fault_next: bool,
}
struct Wire(Rc<RefCell<Bridge>>);
impl netlink::Link for Wire {
    fn raw(&mut self, m: Message) -> Message {
        let mut b = self.0.borrow_mut();
        if std::mem::take(&mut b.fault_next) {
            b.server = server::Server::after_fault();
            return server::after_fault();
        }
        let Bridge { server, window, .. } = &mut *b;
        server.handle(&m, window)
    }
    fn window(&mut self) -> &mut [u8] {
        // One copy at a time, as on the phone.
        let b = unsafe { &mut *self.0.as_ptr() };
        &mut b.window
    }
}

/// A bridge for this thread's Open Runtime side, with a Radio serving
/// `slots` slots online (`online`: net.rs `online`'s 1, a joined network).
pub fn bridge(online: u32, slots: u32) -> Rc<RefCell<Bridge>> {
    net::host::serve(online, slots);
    let b = Rc::new(RefCell::new(Bridge { server: server::Server::new(), window: vec![0; proto::WINDOW], fault_next: false }));
    netlink::host::set(Box::new(Wire(b.clone())));
    b
}

/// A raw request, as an Open Runtime that ignores netlink.rs could send it.
pub fn ask(op: u32, owner: u32, value: u32, arg: u32, w: &[u32]) -> Message {
    netlink::host::with(|l| l.raw(proto::request(op, owner, value, arg, w)))
}

/// Radio's side of the pages: what lwIP (sockets.c) or the emulator's relay does.
pub mod radio {
    use super::net;
    const TX: u32 = 8192;
    const RX: u32 = 16384;
    fn get(slot: usize, i: usize) -> u32 {
        unsafe { net::host::word(slot, i).read_volatile() }
    }
    fn set(slot: usize, i: usize, v: u32) {
        unsafe { net::host::word(slot, i).write_volatile(v) }
    }
    /// The name a connect handed Radio instead of a stand-in address.
    pub fn name(slot: usize) -> String {
        let p = net::host::word(slot, 16) as *const u8;
        let bytes: Vec<u8> = (0..253).map(|k| unsafe { p.add(k).read_volatile() }).take_while(|&b| b != 0).collect();
        String::from_utf8(bytes).unwrap()
    }
    /// Who the server was told owns the slot (word 14), and its command.
    pub fn owner(slot: usize) -> u32 {
        get(slot, 14)
    }
    pub fn command(slot: usize) -> u32 {
        get(slot, 1)
    }
    /// One pass: take new commands (a connect opens at once), and echo
    /// what each open stream sent back to it.
    pub fn pass() {
        for slot in 0..net::SLOTS {
            if get(slot, 0) != get(slot, 2) {
                for i in [8, 9, 12, 13, 15] {
                    set(slot, i, 0);
                }
                let state = match get(slot, 1) {
                    net::CMD_CLOSE => net::IDLE,
                    _ => net::OPEN,
                };
                set(slot, 3, state);
                set(slot, 2, get(slot, 0));
            }
            if get(slot, 3) == net::OPEN && get(slot, 1) == net::CMD_CONNECT {
                let (tx, rx) = net::host::rings(slot);
                while get(slot, 8) != get(slot, 7) && get(slot, 9).wrapping_sub(get(slot, 10)) < RX {
                    let (sent, head) = (get(slot, 8), get(slot, 9));
                    unsafe { rx.add((head % RX) as usize).write_volatile(tx.add((sent % TX) as usize).read_volatile()) };
                    set(slot, 8, sent.wrapping_add(1));
                    set(slot, 9, head.wrapping_add(1));
                }
                // Shut for sending and all of it sent: the peer closes too.
                if get(slot, 11) != 0 && get(slot, 8) == get(slot, 7) {
                    set(slot, 3, net::PEER_CLOSED);
                }
            }
        }
    }
}
