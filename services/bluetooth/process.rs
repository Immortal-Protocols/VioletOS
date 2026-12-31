//! The Bluetooth service (component 23, AArch64): the HCI multiplexer and
//! the Bluetooth host, outside the Open Runtime. See README.md beside this
//! file.
//!
//! One thread, one endpoint, which only the Open Runtime holds. The
//! supervisor maps this process the two HCI pages Radio serves the
//! controller through (targets/moto-g-pure/bt.rs; in QEMU plain memory: no
//! controller) at 0x0944_0000, a 64 KiB window shared with the Open
//! Runtime, 960 KiB of private heap, a Display capability of its own for
//! the pairing prompt, read-only the page Storage writes the bond store's
//! sealing key into, and its own thread (slot 12, up to priority 150) to
//! step down while it gathers its seed (seed.rs); nothing else. server.rs
//! answers.
#[path = "../../runtime/open/heap.rs"]
pub mod heap;
#[path = "../../runtime/open/abi.rs"]
pub mod abi;
#[path = "../../runtime/open/entropy.rs"]
pub mod entropy;
/// The generator's seed, gathered at the services' priority, not above it (seed.rs).
#[path = "seed.rs"]
pub mod seed;
/// This process's seed from the phone's hardware random source.
#[path = "../hwseed.rs"]
mod hwseed;
/// The bond store's sealing (server.rs `seal`), as the Sentinel seals its own.
#[path = "../../system/sentinel/seal.rs"]
pub mod seal;
pub use seal::sha256;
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
/// supervisor.c BT_SEAL_KEY: the sealing key Storage derives from the
/// device root key (storage.rs publish_bluetooth_key), zero until /data opens.
const SEAL_KEY: usize = 0x0932_0000;
/// server.rs `Board::generation`: static, so a restart after a fault keeps it.
static mut GENERATION: u32 = 0;
/// server.rs `Board::prompt_up`, static for the same reason.
static mut PROMPT_UP: bool = false;

/// Starts of this thread: the supervisor starts it again at its entry after
/// a fault (supervisor.c `bt_warm_restart`), with memory as the fault left it.
static STARTS: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

extern "C" {
    /// transport.c: give the core to another thread of the same priority.
    fn yield_cpu();
    /// transport.c: this thread's priority (its TCB is slot 12,
    /// supervisor.c BT_SLOT_TCB, allowed up to 150). Nonzero: refused.
    fn set_own_priority(priority: u32) -> i32;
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
/// them). Seeded from the hardware source and timer jitter, as the Open
/// Runtime's is (entropy.rs), from a hardware seed of its own;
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
    fn power(&mut self, on: bool) {
        hci::power(on);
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
        // Never a gather inside a request (the Open Runtime waits in it):
        // unseeded, refused, and the host's pairing waits (host.rs
        // `take_random`); run() gathers after the answer has gone.
        drbg().fill(out)
    }
    fn display(&mut self, m: Message) -> Message {
        m.call(SLOT_DISPLAY)
    }
    fn seal_key(&self) -> Option<[u8; 32]> {
        let mut k = [0u8; 32];
        for (i, b) in k.iter_mut().enumerate() {
            *b = unsafe { ((SEAL_KEY + i) as *const u8).read_volatile() };
        }
        k.iter().any(|b| *b != 0).then_some(k)
    }
    fn generation(&mut self) -> &mut u32 {
        unsafe { &mut *core::ptr::addr_of_mut!(GENERATION) }
    }
    fn prompt_up(&mut self) -> &mut bool {
        unsafe { &mut *core::ptr::addr_of_mut!(PROMPT_UP) }
    }
    fn restart(&mut self) {
        hci::restart()
    }
}

/// The core for seed.rs: this thread's priority, its yields and the timer.
struct Core;
impl seed::Cpu for Core {
    fn set_priority(&mut self, priority: u32) -> bool {
        unsafe { set_own_priority(priority) == 0 }
    }
    fn yield_now(&mut self) {
        unsafe { yield_cpu() }
    }
    fn counter(&mut self) -> u32 {
        sys::counter() as u32
    }
    fn now_ms(&mut self) -> u64 {
        sys::now_ns() / 1_000_000
    }
}
/// When it last gathered; static, so a restart after a fault keeps it.
static mut SEEDER: seed::Seeder = seed::Seeder::new();

/// Timer jitter across yields to the services (seed.rs: at their priority,
/// not at 150, where a yield reaches none of them, and in parts of at most
/// seed::BUDGET_MS, at most every seed::RETRY_MS), until entropy.rs's
/// estimate says the generator holds 256 bits (until then pairing waits
/// rather than use guessable keys). Whether it is seeded.
fn seed() -> bool {
    unsafe { (*core::ptr::addr_of_mut!(SEEDER)).ensure(drbg(), &mut Core) }
}

fn window() -> &'static mut [u8] {
    unsafe { core::slice::from_raw_parts_mut(WINDOW_VA as *mut u8, proto::WINDOW) }
}

pub fn run() -> ! {
    let warm = STARTS.fetch_add(1, core::sync::atomic::Ordering::Relaxed) > 0;
    // A fault in the middle of a gather left this thread at the services'
    // priority: it serves at the Open Runtime's again.
    unsafe { set_own_priority(seed::SERVING) };
    // After a fault the heap starts afresh, and with it the host and the
    // multiplexer (hci.rs `restart`: the controller is reset at once); a
    // pairing prompt left on Display goes; the bond store is asked of the
    // Open Runtime again. The request being served when it faulted is
    // answered EIO first: the Open Runtime is waiting in that call.
    unsafe {
        heap::HEAP.reset();
        heap::HEAP.add(HEAP, HEAP_BYTES)
    };
    // The supervisor gives a new one after a fault as well. The jitter below
    // still has to follow before the generator is used.
    if let Some(mut seed) = unsafe { hwseed::take(hwseed::BLUETOOTH) } {
        drbg().mix_hardware(&seed);
        hwseed::wipe(&mut seed);
    }
    // Serving comes first: the Open Runtime's btlink::boot() waits in its
    // first call for this thread, which gathers its seed only between
    // requests (below).
    if warm {
        server::after_fault(&mut Phone).reply();
    }
    let mut server = server::Server::new(Phone);
    loop {
        let (badge, m) = Message::receive(SLOT_SERVER);
        if badge != OPEN_RUNTIME {
            continue;
        }
        server.handle(&m, window()).reply();
        // Answered: nobody waits on this thread now. While unseeded, one
        // part of the gather (seed.rs: at most BUDGET_MS, at the services'
        // priority, at most every RETRY_MS); the Open Runtime's next call
        // waits for that part at most.
        seed();
    }
}
