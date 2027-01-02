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
            BOOT => with_words(crate::protocol::Message::new(0, 0, rt::MAX_APPS as u32), &[0, kernel::pool::PAGES as u64, kernel::pool::PAGES as u64]),
            IMAGE => answer(Err(crate::open::errno::ENOMEM)),
            SEAL => answer(Ok(())),
            _ => server.handle(crate::open::server::SYSTEM, &m, window),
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

/// Pool pages of a host phone: 64 MiB.
const POOL_PAGES: usize = kernel::pool::MOST;

pub struct Phone {
    pub rt: &'static mut rt::Runtime,
    busy_since: u64,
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
        let slices: Vec<u32> = (0..rt::MAX_APPS as u32).map(|j| 501 + j).collect();
        let server = crate::open::server::Server::new(crate::open::pool::Kernel::new(), crate::open::pool::Pool::with_pages(kernel::pool::PAGES), slices, kernel::pool::PAGES);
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
        let bt = crate::btservice::service(crate::bluetooth::Air::new(), true);
        rt::btremote::host::set(Box::new(BtWire(bt)));
        let _ = POOL_PAGES;
        Phone { rt: rt::start(), busy_since: 0 }
    }
    /// One pass of the serve loop (mod.rs `pass`).
    pub fn pass(&mut self) {
        self.rt.pass(&mut self.busy_since);
    }
    /// The runtime's log so far, and every service's.
    pub fn log(&self) -> String {
        serial::text()
    }
    /// A fault for the runtime's endpoint: served on the next pass.
    pub fn fault(&mut self, f: Fault) {
        sel4(|s| s.faults.push_back(f));
    }
}

crate::own_process!(the_shipped_runtime_boots_on_a_host, {
    let p = Phone::boot(Image::new());
    let log = p.log();
    println!("{log}");
    assert!(log.contains("ready:"), "{log}");
});
