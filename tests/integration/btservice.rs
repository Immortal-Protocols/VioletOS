//! The Bluetooth service (component 23: services/bluetooth/server.rs with
//! proto.rs) and the Open Runtime's side of it (runtime/open/btremote.rs),
//! both shipped and unchanged, joined by an in-memory link. The service's
//! `Board` is the air's fake controller under the shipped multiplexer
//! (crate::bluetooth) and, for the pairing prompt, the shipped Display
//! called with the service's own badge, as process.rs does on the phone.
pub use crate::open::abi;
pub use crate::open::bluetooth;
pub use crate::open::hcimux as mux;
pub use crate::protocol::Message;

#[path = "../../services/bluetooth/proto.rs"]
pub mod proto;
#[path = "../../system/sentinel/seal.rs"]
pub mod seal;
/// The service's hci.rs over two pages in memory (hci.rs `pages`), for what
/// it does to the controller's rings itself; and its clock.
#[path = "../../runtime/open/hci.rs"]
pub mod hci;
pub mod sys {
    std::thread_local!(static NOW_NS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) });
    pub fn now_ns() -> u64 {
        NOW_NS.with(|n| n.get())
    }
    pub fn advance_ms(ms: u64) {
        NOW_NS.with(|n| n.set(n.get() + ms * 1_000_000))
    }
}
#[path = "../../services/bluetooth/server.rs"]
pub mod server;
/// The service's random seed (process.rs `seed`): gathered at the services'
/// priority, never at the one it serves at (scenarios/corewait.rs).
pub use crate::open::entropy;
#[path = "../../services/bluetooth/seed.rs"]
pub mod seed;
/// The requests btremote.rs may send: the shipped table (runtime/open/services.rs).
pub use crate::open::services;
/// The Open Runtime's side.
#[path = "../../runtime/open/btremote.rs"]
pub mod btremote;

use crate::bluetooth::Air;
use std::cell::RefCell;
use std::rc::Rc;

/// The phone as the service sees it: the controller's air, Display (when a
/// World runs one) on the service's own capability, and the sealing key
/// from that World's Storage (mount.rs `derived`, as storage.rs hands it);
/// `key` set: that key instead.
pub struct Phone {
    pub air: Air,
    pub display: bool,
    pub key: Option<[u8; 32]>,
    pub generation: u32,
    pub prompt_up: bool,
    /// The board powers its controller only while asked (moto-g-play-2024).
    pub on_demand: bool,
}
impl server::Board for Phone {
    fn now_us(&self) -> u64 {
        self.air.now_ms * 1000
    }
    fn up(&self) -> bool {
        self.air.on
    }
    fn power(&mut self, on: bool) {
        if self.on_demand {
            self.air.on = on;
        }
    }
    fn open(&mut self, pid: u32, app: &[u8], system: bool) -> Option<u8> {
        self.air.mux.open(pid, app, system)
    }
    fn close(&mut self, c: u8) {
        let now = self.air.now_ms;
        self.air.mux.close(c, now);
        self.air.exchange();
    }
    fn tick(&mut self) {
        self.air.exchange();
    }
    fn clients(&self) -> usize {
        self.air.mux.clients()
    }
    fn readable(&mut self, c: u8) -> bool {
        self.air.exchange();
        self.air.on && self.air.mux.readable(c)
    }
    fn writable(&mut self, c: u8) -> bool {
        self.air.on && self.air.mux.writable(c)
    }
    fn take(&mut self, c: u8, max: usize) -> Option<Vec<u8>> {
        self.air.exchange();
        let mut p = self.air.mux.take(c)?;
        p.truncate(max);
        Some(p)
    }
    fn send(&mut self, c: u8, p: &[u8]) -> Result<(), mux::Refusal> {
        let now = self.air.now_ms;
        let r = self.air.mux.write(c, p, now);
        self.air.exchange();
        r
    }
    fn random(&mut self, out: &mut [u8]) -> bool {
        for b in out.iter_mut() {
            *b = self.air.rand();
        }
        true
    }
    fn display(&mut self, m: Message) -> Message {
        if !self.display {
            return Message::error(crate::protocol::DENIED);
        }
        crate::display::with(|d, b| d.call(b, crate::display::server::BLUETOOTH, m))
    }
    fn seal_key(&self) -> Option<[u8; 32]> {
        self.key.or_else(crate::storage::bluetooth_key)
    }
    fn generation(&mut self) -> &mut u32 {
        &mut self.generation
    }
    fn prompt_up(&mut self) -> &mut bool {
        &mut self.prompt_up
    }
    /// The fake controller is reset as hci.rs `restart` resets the real one
    /// (the reset itself: the_controller_is_reset_at_once_after_a_fault).
    fn restart(&mut self) {
        self.air.reset();
    }
}

pub struct Svc {
    pub server: server::Server<Phone>,
    pub window: Vec<u8>,
    /// The next request faults the service: as the supervisor and
    /// process.rs do then, a fresh server (its heap: the host and the
    /// multiplexer) answers it (server.rs `after_fault`: EIO, after
    /// Display's prompt is withdrawn and the controller reset). The
    /// generation and whether a prompt is up are static memory on the
    /// phone: they stay.
    pub fault_next: bool,
}
struct Wire(Rc<RefCell<Svc>>);
impl btremote::Link for Wire {
    fn raw(&mut self, m: Message) -> Message {
        let mut s = self.0.borrow_mut();
        if std::mem::take(&mut s.fault_next) {
            let b = &mut s.server.b;
            let phone = Phone { air: std::mem::replace(&mut b.air, Air::new()), display: b.display, key: b.key, generation: b.generation, on_demand: b.on_demand, prompt_up: b.prompt_up };
            s.server = server::Server::new(phone);
            return server::after_fault(&mut s.server.b);
        }
        let Svc { server, window, .. } = &mut *s;
        server.handle(&m, window)
    }
    fn window(&mut self) -> &mut [u8] {
        // One copy at a time, as on the phone.
        let s = unsafe { &mut *self.0.as_ptr() };
        &mut s.window
    }
}

/// A Bluetooth service for this thread's Open Runtime side, its air given.
pub fn service(air: Air, display: bool) -> Rc<RefCell<Svc>> {
    let phone = Phone { air, display, key: None, generation: 0, prompt_up: false, on_demand: false };
    let s = Rc::new(RefCell::new(Svc { server: server::Server::new(phone), window: vec![0; proto::WINDOW], fault_next: false }));
    btremote::host::set(Box::new(Wire(s.clone())));
    s
}

/// A raw request, as an Open Runtime that ignores btremote.rs could send it.
pub fn ask(op: u32, owner: u32, value: u32, arg: u32) -> Message {
    btremote::host::with(|l| l.raw(proto::request(op, owner, value, arg)))
}

/// The bond store's file as the Open Runtime's file system keeps it.
#[derive(Default, Clone)]
pub struct Disk(pub Option<Vec<u8>>);
impl Disk {
    /// What it holds, opened with the World's sealing key (the generation
    /// line, then the host's store); None if it does not open.
    pub fn opened(&self) -> Option<String> {
        let key = crate::storage::bluetooth_key()?;
        let text = String::from_utf8(self.0.clone()?).ok()?;
        seal::Sealer::new(key).open(server::SEAL_LABEL, &text).map(|p| String::from_utf8_lossy(&p).into_owned())
    }
}
impl btremote::Bonds for Disk {
    fn load(&mut self) -> Option<Vec<u8>> {
        Some(self.0.clone().unwrap_or_default())
    }
    fn save(&mut self, bytes: &[u8]) {
        self.0 = Some(bytes.to_vec());
    }
}

/// The Open Runtime's passes for `ms` milliseconds, 10 ms each: the air and
/// its remotes move on, and each pass ticks the service (btremote.rs
/// `btlink::pass`, /data open). The HID events the ticks brought back.
pub fn run_ms(s: &Rc<RefCell<Svc>>, disk: &mut Disk, ms: u64) -> Vec<(u64, u16, u16, i32, i32, i32)> {
    let mut events = Vec::new();
    for _ in 0..ms / 10 {
        let now = {
            let mut s = s.borrow_mut();
            let air = &mut s.server.b.air;
            air.now_ms += 10;
            let now = air.now_ms;
            for i in 0..air.remotes.len() {
                air.remotes[i].host.tick(now);
                air.settle_remote(i);
            }
            now
        };
        events.extend(btremote::btlink::pass(disk, true, now * 1_000_000));
    }
    events
}

/// Every line client `c` (a btremote handle) can read now.
pub fn lines(c: u8) -> Vec<String> {
    let mut out = Vec::new();
    while let Some(l) = btremote::btlink::read(c, 1024) {
        if l.is_empty() {
            break;
        }
        out.push(String::from_utf8_lossy(&l).trim_end().to_string());
    }
    out
}
