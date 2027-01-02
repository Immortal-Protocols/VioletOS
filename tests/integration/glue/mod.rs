//! The kernel under the whole Open Runtime (glue/runtime.rs), for a host.
//!
//! That library is the phone's runtime as the image builds it. What it
//! reaches outside itself is here and nowhere else:
//!
//!   - seL4's calls, by the names sel4.c gives them (`open_*`): threads,
//!     capabilities, the fault endpoint. A test puts a fault in the queue
//!     (an app's system call), makes a pass of the loop, and reads the reply.
//!   - Memory at the fixed addresses of the runtime's map (`open_host_fixed`):
//!     the regions below, each where the supervisor maps it.
//!   - The services it asks: the process manager, the file bridge, the
//!     network bridge and the Bluetooth service are the shipped servers this
//!     crate already builds, behind the link each runtime module has for a
//!     host; Display and Runtime's lanes are the endpoints kernel/ serves.
//!
//! The runtime keeps state in statics (it is one process), so each test
//! that boots a `Phone` runs in a process of its own (`own_process!`).
use crate::kernel::{self, clock};
use open_runtime::process as rt;
use open_runtime::protocol as rp;
use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;

mod phone;
pub use phone::*;

/// The two crates build runtime/protocol.rs each: the same `Message`.
pub fn to_rt(m: crate::protocol::Message) -> rp::Message {
    unsafe { core::mem::transmute(m) }
}
pub fn from_rt(m: rp::Message) -> crate::protocol::Message {
    unsafe { core::mem::transmute(m) }
}

/// A fault as the kernel delivers it to the runtime's endpoint.
#[derive(Clone, Copy, Default)]
pub struct Fault {
    pub badge: u64,
    pub label: u32,
    pub length: u32,
    pub mrs: [u64; 16],
}

#[derive(Default)]
pub struct Sel4 {
    /// Faults waiting at the endpoint, oldest first.
    pub faults: VecDeque<Fault>,
    /// The reply to the fault received last, if the runtime answered it.
    pub reply: Option<Vec<u64>>,
    /// Replies sent later, to a saved caller: (slot, words).
    pub sent: Vec<(u32, Vec<u64>)>,
    /// Capability slots the supervisor left empty (a copy from one fails).
    pub empty: Vec<u32>,
    /// Threads: TCB slot -> registers written, and whether it runs.
    pub tcbs: BTreeMap<u32, (Vec<u64>, bool)>,
    /// Every call made, by name (for tests that count them).
    pub calls: BTreeMap<&'static str, u32>,
    /// The timer's deadline, if armed (ns).
    pub timer: Option<u64>,
    /// Pending notification badges (`open_poll`, `open_wait`).
    pub badges: u32,
}
thread_local!(static SEL4: RefCell<Sel4> = RefCell::new(Sel4::default()));
pub fn sel4<R>(f: impl FnOnce(&mut Sel4) -> R) -> R {
    SEL4.with(|s| f(&mut s.borrow_mut()))
}
fn count(name: &'static str) {
    sel4(|s| *s.calls.entry(name).or_default() += 1);
}

/// The test cannot go on, and this may be under a call from the runtime
/// (`extern "C"`: a panic there cannot unwind). Say why and end the process,
/// which is this test alone (`own_process!`).
fn stop(why: &str) -> ! {
    eprintln!("{why}\n{}", std::backtrace::Backtrace::force_capture());
    std::process::exit(101)
}

/// A read or write of memory that is not there is almost always a fixed
/// address of the phone's map that nothing has put behind `sys::fixed` yet:
/// say where it was made.
pub fn watch_for_bad_addresses() {
    extern "C" {
        fn signal(sig: i32, handler: extern "C" fn(i32)) -> usize;
    }
    extern "C" fn on_fault(sig: i32) {
        stop(&format!("signal {sig}: memory that is not there was touched (a fixed address not behind sys::fixed?)"));
    }
    // SIGBUS (10 on macOS, 7 on Linux) and SIGSEGV (11).
    for sig in [7, 10, 11] {
        unsafe { signal(sig, on_fault) };
    }
}

// ---- memory at fixed addresses ----

/// The regions of the runtime's map a host phone has: (first address,
/// bytes). An address outside them is a bug in the test or a use nobody
/// has put behind `sys::fixed` yet.
const REGIONS: &[(usize, usize, &str)] = &[
    (0x0800_0000, 0x0100_0000, "the screen surfaces"),
    (0x0900_0000, 0x1000, "the log page"),
    (0x0912_2000, 0x1000, "the hardware seed page"),
    (0x0917_0000, 0x1000, "the process manager's status page"),
    (0x1000_0000, 0x0600_0000, "the /apps image"),
];
const POOL_VA: usize = 0x2000_0000;
thread_local!(static FIXED: RefCell<BTreeMap<usize, Box<[u8]>>> = RefCell::new(BTreeMap::new()));
fn region(addr: usize, len: usize) -> usize {
    if addr >= POOL_VA {
        // A pool page, which the fake kernel keeps (kernel/ `pool`).
        let page = kernel::sys::PAGE;
        let index = (addr - POOL_VA) / page;
        assert!((addr - POOL_VA) % page + len <= page, "a pool address of more than its page: {addr:#x}+{len}");
        return kernel::pool::page_va(index as u32) + (addr - POOL_VA) % page;
    }
    let Some(&(base, size, _)) = REGIONS.iter().find(|r| addr >= r.0 && addr + len <= r.0 + r.1) else {
        stop(&format!("fixed address {addr:#x} (+{len}) is in no region the host phone has (glue/mod.rs REGIONS)"));
    };
    FIXED.with(|f| {
        let mut f = f.borrow_mut();
        let r = f.entry(base).or_insert_with(|| vec![0u8; size].into_boxed_slice());
        r.as_mut_ptr() as usize + (addr - base)
    })
}
/// The bytes of a region, for a test to fill or read.
pub fn fixed_bytes(addr: usize, len: usize) -> &'static mut [u8] {
    unsafe { core::slice::from_raw_parts_mut(region(addr, len) as *mut u8, len) }
}

#[no_mangle]
extern "C" fn open_host_fixed(addr: usize, len: usize) -> usize {
    region(addr, len)
}
#[no_mangle]
extern "C" fn open_host_counter() -> u64 {
    clock::now_ns()
}
#[no_mangle]
extern "C" fn open_host_counter_hz() -> u64 {
    1_000_000_000
}
#[no_mangle]
extern "C" fn open_host_log(bytes: *const u8, len: usize) {
    let text = String::from_utf8_lossy(unsafe { core::slice::from_raw_parts(bytes, len) }).into_owned();
    for line in text.lines() {
        kernel::serial::write(line.strip_prefix("[open] ").unwrap_or(line).to_string());
    }
}

// ---- seL4, as sel4.c names its calls ----

#[no_mangle]
extern "C" fn open_retype(_untyped: u32, _kind: u32, _bits: u32, _root: u32, _slot: u32) -> i32 {
    count("retype");
    0
}
#[no_mangle]
extern "C" fn open_object_type(which: u32) -> u32 {
    which
}
#[no_mangle]
extern "C" fn open_page_map(_frame: u32, _pd: u32, _va: usize, _writable: i32, _cached: i32, _exec: i32) -> i32 {
    count("page_map");
    0
}
#[no_mangle]
extern "C" fn open_page_unmap(_frame: u32) -> i32 {
    0
}
#[no_mangle]
extern "C" fn open_page_unify(_frame: u32, _bytes: u32) -> i32 {
    0
}
#[no_mangle]
extern "C" fn open_pt_map(_pt: u32, _pd: u32, _va: usize) -> i32 {
    0
}
#[no_mangle]
extern "C" fn open_pt_unmap(_pt: u32) -> i32 {
    0
}
#[no_mangle]
extern "C" fn open_asid_assign(_pool: u32, _pd: u32) -> i32 {
    0
}
#[no_mangle]
extern "C" fn open_cnode_copy(_root: u32, _dest: u32, _bits: u32, _src_root: u32, src: u32, _src_bits: u32) -> i32 {
    count("cnode_copy");
    // seL4_FailedLookup for a slot with nothing in it.
    if sel4(|s| s.empty.contains(&src)) { 6 } else { 0 }
}
#[no_mangle]
extern "C" fn open_cnode_mint(_root: u32, _dest: u32, _bits: u32, _src_root: u32, _src: u32, _src_bits: u32, _rights: u32, _badge: u32) -> i32 {
    count("cnode_mint");
    0
}
#[no_mangle]
extern "C" fn open_cnode_delete(_root: u32, _slot: u32, _bits: u32) -> i32 {
    0
}
#[no_mangle]
extern "C" fn open_cnode_revoke(_root: u32, _slot: u32, _bits: u32) -> i32 {
    0
}
#[no_mangle]
extern "C" fn open_save_caller(_root: u32, slot: u32, _bits: u32) -> i32 {
    count("save_caller");
    let _ = slot;
    0
}
#[no_mangle]
extern "C" fn open_cnode_move(_root: u32, _dest: u32, _bits: u32, _src: u32, _src_bits: u32) -> i32 {
    0
}
#[no_mangle]
extern "C" fn open_is_mcs() -> i32 {
    0
}
#[no_mangle]
extern "C" fn open_tcb_schedule(_tcb: u32, _authority: u32, _priority: u32, _sc: u32, _fault_ep: u32, _control: u32, _budget_us: u32, _period_us: u32, _core: u32) -> i32 {
    0
}
#[no_mangle]
extern "C" fn open_cores() -> u32 {
    1
}
#[no_mangle]
extern "C" fn open_tcb_configure(_tcb: u32, _fault_ep: u32, _cspace: u32, _cspace_bits: u32, _vspace: u32) -> i32 {
    count("tcb_configure");
    0
}
#[no_mangle]
extern "C" fn open_tcb_priority(_tcb: u32, _authority: u32, _priority: u32) -> i32 {
    0
}
#[no_mangle]
extern "C" fn open_tcb_write(tcb: u32, resume: i32, regs: *const u32) -> i32 {
    let r: Vec<u64> = unsafe { core::slice::from_raw_parts(regs, 19) }.iter().map(|&w| w as u64).collect();
    sel4(|s| s.tcbs.insert(tcb, (r, resume != 0)));
    0
}
#[no_mangle]
extern "C" fn open_tcb_read(tcb: u32, regs: *mut u32) -> i32 {
    sel4(|s| {
        if let Some((r, _)) = s.tcbs.get(&tcb) {
            for (i, w) in r.iter().take(19).enumerate() {
                unsafe { regs.add(i).write(*w as u32) };
            }
        }
    });
    0
}
/// The AArch64 thread's registers, as sys.rs `Regs64` lays them out.
pub const REGS64: usize = 36;
#[no_mangle]
extern "C" fn open_tcb_write64(tcb: u32, resume: i32, regs: *const u64) -> i32 {
    count("tcb_write");
    let r = unsafe { core::slice::from_raw_parts(regs, REGS64) }.to_vec();
    sel4(|s| s.tcbs.insert(tcb, (r, resume != 0)));
    0
}
#[no_mangle]
extern "C" fn open_tcb_read64(tcb: u32, regs: *mut u64) -> i32 {
    sel4(|s| {
        if let Some((r, _)) = s.tcbs.get(&tcb) {
            for (i, w) in r.iter().enumerate() {
                unsafe { regs.add(i).write(*w) };
            }
        }
    });
    0
}
#[no_mangle]
extern "C" fn open_tcb_set_tls(_tcb: u32, _base: usize) -> i32 {
    0
}
#[no_mangle]
extern "C" fn open_tcb_suspend(tcb: u32) -> i32 {
    // Its own thread: the runtime gave up (mod.rs `halt`, a failed start).
    if tcb == rt::sys::SLOT_AUTHORITY {
        stop(&format!("the runtime suspended itself:\n{}", kernel::serial::text()));
    }
    sel4(|s| {
        if let Some(t) = s.tcbs.get_mut(&tcb) {
            t.1 = false;
        }
    });
    0
}
#[no_mangle]
extern "C" fn open_tcb_resume(tcb: u32) -> i32 {
    sel4(|s| {
        if let Some(t) = s.tcbs.get_mut(&tcb) {
            t.1 = true;
        }
    });
    0
}
#[no_mangle]
extern "C" fn open_receive64(_ep: u32, block: i32, badge: *mut u64, mrs: *mut u64) -> u32 {
    let next = sel4(|s| {
        s.reply = None;
        s.faults.pop_front()
    });
    match next {
        Some(f) => {
            unsafe {
                badge.write(f.badge);
                core::ptr::copy_nonoverlapping(f.mrs.as_ptr(), mrs, 16);
            }
            f.label << 16 | f.length
        }
        None => {
            // A blocking receive with nothing waiting: time passes to the
            // timer's deadline (or a moment), and nothing arrives.
            if block != 0 {
                let now = clock::now_ns();
                let due = sel4(|s| s.timer.take()).unwrap_or(now + 1_000_000);
                clock::set_ns(due.max(now));
            }
            unsafe { badge.write(0) };
            0
        }
    }
}
#[no_mangle]
extern "C" fn open_reply64(mrs: *const u64, length: u32) {
    let words = unsafe { core::slice::from_raw_parts(mrs, length as usize) }.to_vec();
    sel4(|s| s.reply = Some(words));
}
#[no_mangle]
extern "C" fn open_send64(cap: u32, mrs: *const u64, length: u32) {
    let words = unsafe { core::slice::from_raw_parts(mrs, length as usize) }.to_vec();
    sel4(|s| s.sent.push((cap, words)));
}
#[no_mangle]
extern "C" fn open_yield() {
    // The others run for a while, never the same while: the jitter the
    // runtime seeds its generator from (sys.rs `entropy_collect`).
    thread_local!(static STEP: std::cell::Cell<u64> = const { std::cell::Cell::new(0x9e37_79b9_7f4a_7c15) });
    let r = STEP.with(|s| {
        let mut x = s.get();
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        s.set(x);
        x
    });
    clock::advance_ns(40_000 + r % 173_000);
}
#[no_mangle]
extern "C" fn open_copy(dst: *mut u8, src: *const u8, n: u32) {
    unsafe { core::ptr::copy(src, dst, n as usize) }
}
#[no_mangle]
extern "C" fn open_timer_arm(ticks: u32) {
    sel4(|s| s.timer = Some(clock::now_ns() + ticks as u64));
}
#[no_mangle]
extern "C" fn open_timer_stop() {
    sel4(|s| s.timer = None);
}
#[no_mangle]
extern "C" fn open_irq_ack(_handler: u32) -> i32 {
    0
}
#[no_mangle]
extern "C" fn open_wait(_notification: u32) -> u32 {
    clock::advance_ns(100_000);
    sel4(|s| core::mem::take(&mut s.badges))
}
#[no_mangle]
extern "C" fn open_poll(_notification: u32) -> u32 {
    sel4(|s| core::mem::take(&mut s.badges))
}
#[no_mangle]
extern "C" fn open_build_epoch() -> u64 {
    1_800_000_000
}

// ---- BearSSL's two, as services/sentinel/crypto.c names them ----

#[no_mangle]
extern "C" fn sentinel_sha256(data: *const u8, len: usize, out: *mut u8) {
    let d = crate::open::sha256(unsafe { core::slice::from_raw_parts(data, len) });
    unsafe { core::ptr::copy_nonoverlapping(d.as_ptr(), out, 32) };
}
#[no_mangle]
extern "C" fn sentinel_p256_verify(_key: *const u8, _hash: *const u8, _sig: *const u8, _sig_len: usize) -> i32 {
    // No test here signs anything for it yet: every signature is refused.
    0
}

/// Run the test this is called from in a process of its own: the test
/// binary started again for that one test. The runtime's statics are then
/// as a boot finds them, whatever ran before, and the tests run side by side.
pub fn in_own_process(test: &str, body: impl FnOnce()) {
    if std::env::var_os("VIOLET_GLUE_CHILD").is_some() {
        return body();
    }
    let exe = std::env::current_exe().expect("the test binary");
    let out = std::process::Command::new(exe)
        .args(["--exact", test, "--test-threads=1", "--nocapture"])
        .env("VIOLET_GLUE_CHILD", "1")
        .output()
        .expect("the test binary starts");
    // VIOLET_GLUE_SHOW=1: what the test printed, also when it passed.
    if std::env::var_os("VIOLET_GLUE_SHOW").is_some() {
        eprintln!("{}\n{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    }
    assert!(out.status.success(), "{test} in its own process: {}\n{}\n{}", out.status, String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
}
/// `own_process!(name, { body })`: the body of test `name` of this module.
#[macro_export]
macro_rules! own_process {
    ($name:ident, $body:block) => {
        #[test]
        fn $name() {
            let path = concat!(module_path!(), "::", stringify!($name));
            // (The harness names a test without the crate's name.)
            let path = path.split_once("::").map_or(path, |p| p.1);
            $crate::glue::in_own_process(path, || $body);
        }
    };
}
