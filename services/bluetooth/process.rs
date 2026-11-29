//! The Bluetooth service (component 23, AArch64): the HCI multiplexer and
//! the Bluetooth host, outside the Open Runtime. See README.md beside this
//! file.
//!
//! One thread, one endpoint, which only the Open Runtime holds. The
//! supervisor maps this process the two HCI pages Radio serves the
//! controller through (targets/moto-g-pure/bt.rs; in QEMU plain memory: no
//! controller) at 0x0944_0000, a 64 KiB window shared with the Open
//! Runtime, 960 KiB of private heap, and a Display capability of its own for
//! the pairing prompt; nothing else. server.rs answers.
#[path = "../../runtime/open/heap.rs"]
pub mod heap;
#[path = "../../runtime/open/abi.rs"]
pub mod abi;
#[path = "../../runtime/open/entropy.rs"]
pub mod entropy;
#[path = "../storage/sha256.rs"]
pub mod sha256;
/// The controller's pages and the multiplexer (runtime/open/hcimux.rs).
#[path = "../../runtime/open/hci.rs"]
pub mod hci;
/// The host (services/bluetooth) and its pass, as the Open Runtime ran it.
#[path = "../../runtime/open/bluetooth.rs"]
pub mod bluetooth;
#[path = "proto.rs"]
pub mod proto;
#[path = "server.rs"]
pub mod server;
pub use crate::protocol::Message;
pub use hci::mux;

/// The Open Runtime's badge on this endpoint (supervisor.c OPEN_RUNTIME_BADGE).
const OPEN_RUNTIME: u32 = 9;
/// Capability slots (supervisor.c BT): the endpoint (server side), Display's.
const SLOT_SERVER: u32 = 1;
const SLOT_DISPLAY: u32 = 2;
/// supervisor.c BT_HEAP, BT_HEAP_BYTES, BT_WINDOW (the 1 MiB section's
/// last 64 KiB are the stack).
const HEAP: usize = 0x0280_0000;
const HEAP_BYTES: usize = 0xf_0000;
const WINDOW_VA: usize = 0x0930_0000;

/// Starts of this thread: the supervisor starts it again at its entry after
/// a fault (supervisor.c `bt_warm_restart`), with memory as the fault left it.
static STARTS: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

extern "C" {
    /// transport.c: give the core to another thread of the same priority.
    fn yield_cpu();
}

pub mod sys {
    pub fn counter() -> u64 {
        let c: u64;
        unsafe { core::arch::asm!("isb", "mrs {t}, cntvct_el0", t = out(reg) c, options(nomem, nostack, preserves_flags)) };
        c
    }
    /// Nanoseconds from the generic timer's virtual counter.
    pub fn now_ns() -> u64 {
        let c = counter();
        let hz: u64;
        unsafe { core::arch::asm!("mrs {f}, cntfrq_el0", f = out(reg) hz, options(nomem, nostack, preserves_flags)) };
        let hz = (hz & 0xffff_ffff).max(1);
        (c / hz) * 1_000_000_000 + (c % hz) * 1_000_000_000 / hz
    }
}

fn sha(data: &[u8]) -> [u8; 32] {
    let mut h = sha256::Sha256::new();
    h.update(data);
    h.finish()
}

/// This process's own random generator, for the Security Manager's keys and
/// nonces (not the Open Runtime's: a compromised runtime must not choose
/// them). Seeded from timer jitter, as the Open Runtime's is (entropy.rs);
/// static, so a restart after a fault keeps it.
static mut DRBG: Option<entropy::Drbg> = None;
fn drbg() -> &'static mut entropy::Drbg {
    unsafe { (*core::ptr::addr_of_mut!(DRBG)).get_or_insert_with(|| entropy::Drbg::new(sha)) }
}

/// The phone: hci.rs over the pages, the generator, Display.
struct Phone;
impl server::Board for Phone {
    fn now_us(&self) -> u64 {
        sys::now_ns() / 1000
    }
    fn up(&self) -> bool {
        hci::up()
    }
    fn open(&mut self, pid: u32, app: &[u8], system: bool) -> Option<u8> {
        hci::open(pid, app, system)
    }
    fn close(&mut self, c: u8) {
        hci::close(c)
    }
    fn tick(&mut self) {
        hci::tick()
    }
    fn clients(&self) -> usize {
        hci::clients()
    }
    fn readable(&mut self, c: u8) -> bool {
        hci::readable(c)
    }
    fn writable(&mut self, c: u8) -> bool {
        hci::writable(c)
    }
    fn take(&mut self, c: u8, max: usize) -> Option<alloc::vec::Vec<u8>> {
        hci::take(c, max)
    }
    fn send(&mut self, c: u8, p: &[u8]) -> Result<(), mux::Refusal> {
        hci::send(c, p)
    }
    fn random(&mut self, out: &mut [u8]) -> bool {
        let d = drbg();
        if !d.seeded() {
            seed();
        }
        d.fill(out)
    }
    fn display(&mut self, m: Message) -> Message {
        m.call(SLOT_DISPLAY)
    }
}

/// Timer jitter across yields to the other threads, until entropy.rs's
/// estimate says the generator holds 256 bits (else it stays unseeded and
/// pairing fails rather than use guessable keys).
fn seed() {
    let _ = entropy::gather(drbg(), &mut || {
        unsafe { yield_cpu() };
        sys::counter() as u32
    });
}

fn window() -> &'static mut [u8] {
    unsafe { core::slice::from_raw_parts_mut(WINDOW_VA as *mut u8, proto::WINDOW) }
}

pub fn run() -> ! {
    let warm = STARTS.fetch_add(1, core::sync::atomic::Ordering::Relaxed) > 0;
    // After a fault the heap starts afresh, and with it the host and the
    // multiplexer (hci.rs `forget`: the controller is reset before the next
    // one sends anything); the bond store is asked of the Open Runtime
    // again. The request being served when it faulted is answered EIO
    // first: the Open Runtime is waiting in that call.
    unsafe {
        heap::HEAP.reset();
        heap::HEAP.add(HEAP, HEAP_BYTES)
    };
    if warm {
        hci::forget();
        server::after_fault().reply();
    } else {
        // At start, while the other services run beside it.
        seed();
    }
    let mut server = server::Server::new(Phone);
    loop {
        let (badge, m) = Message::receive(SLOT_SERVER);
        if badge != OPEN_RUNTIME {
            continue;
        }
        server.handle(&m, window()).reply();
    }
}
