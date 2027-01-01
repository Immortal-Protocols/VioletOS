//! Measurement images only (cfg measure_rt): what one more Open Runtime
//! costs (docs/open-runtime-instances.md). The supervisor starts several
//! copies of this package (system/supervisor/measure_rt.h) and gives each a
//! config page at CONFIG, which the host harness (tools/measure_rt/) also
//! reads and writes through the guest's RAM. The page is the only channel:
//!
//! - the supervisor writes the instance number and the image's ranges;
//! - this runtime publishes its counters there on every pass of its loop
//!   (passes, calls served, wakes), so the harness can read idle cost
//!   without a log line or a request that would wake it;
//! - the harness asks for a memory scan (non-zero pages of each range this
//!   runtime maps privately), an app launch, or a frame benchmark on the app
//!   in front, by bumping a sequence word.
//!
//! Nothing here enforces the split's rules (docs/open-runtime-split.md).
use alloc::string::String;
use core::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// supervisor measure_rt.h MRT_CONFIG_VA.
pub const CONFIG: usize = 0x091f_0000;
pub const MAGIC: u32 = 0x3154_524d; // "MRT1"

// Words of the config page. 0-15 the supervisor's.
pub const W_MAGIC: usize = 0;
pub const W_INSTANCE: usize = 1;
pub const W_COUNT: usize = 2;
pub const W_FLAGS: usize = 3;
pub const W_CODE_END: usize = 4;
pub const W_DATA_END: usize = 5;
pub const W_IMAGE_END: usize = 6;
pub const W_STACK_TOP: usize = 7;
pub const W_STACK_PAGES: usize = 8;
/// Flag: this runtime starts Home (runtime 0 only, unless the harness says).
pub const F_HOME: u32 = 1;
// 16-47: published by this runtime.
pub const W_STATE: usize = 16; // 1 entered, 2 heap mapped, 3 ready, 4 home started
pub const W_ENTER_NS: usize = 18; // u64
pub const W_READY_NS: usize = 20; // u64
pub const W_NOW_NS: usize = 22; // u64
pub const W_PASSES: usize = 24; // u64
pub const W_CALLS: usize = 26; // u64
pub const W_WAKES: usize = 28; // u64: timer and other notifications
pub const W_APPS: usize = 30;
pub const W_HEAP_USED_KIB: usize = 31;
pub const W_HEAP_TOTAL_KIB: usize = 32;
pub const W_POOL_FREE: usize = 33;
pub const W_FIRST_APP_NS: usize = 34; // u64: the launched app's first call
pub const W_HEAP_NS: usize = 36; // u64: when the process manager had mapped the heap
pub const W_SEEDED_NS: usize = 38; // u64: when the random generator was seeded
// 48-63: requests from the harness and their answers.
pub const W_SCAN_SEQ: usize = 48;
pub const W_SCAN_ACK: usize = 49;
pub const W_LAUNCH_SEQ: usize = 50;
pub const W_LAUNCH_ACK: usize = 51;
pub const W_LAUNCH_RESULT: usize = 52; // app index, or 0x8000_0000 | reason
pub const W_BENCH_SEQ: usize = 53;
pub const W_BENCH_ACK: usize = 54;
pub const W_LAUNCH_NS: usize = 56; // u64: when the launch was asked for
// 64-95: the last scan, in pages (4 KiB): heap touched, heap in use (KiB),
// surfaces touched, stack touched, data touched, bss touched, scan time (us).
pub const W_SCAN: usize = 64;
// 128-191 (256 bytes): paths to launch, one per line; the first goes in front.
pub const W_PATHS: usize = 128;
pub const PATHS_BYTES: usize = 256;

fn page() -> *mut u32 {
    CONFIG as *mut u32
}
pub fn get(i: usize) -> u32 {
    unsafe { page().add(i).read_volatile() }
}
pub fn set(i: usize, v: u32) {
    unsafe { page().add(i).write_volatile(v) }
}
pub fn set64(i: usize, v: u64) {
    set(i, v as u32);
    set(i + 1, (v >> 32) as u32);
}
/// The config page is there (a measurement supervisor mapped it).
pub fn present() -> bool {
    get(W_MAGIC) == MAGIC
}
/// This runtime's number: 0 the first (OPEN_SYS's place), 1.. the others.
pub fn instance() -> u32 {
    if present() { get(W_INSTANCE) } else { 0 }
}
pub fn primary() -> bool {
    instance() == 0
}
pub fn starts_home() -> bool {
    !present() || get(W_FLAGS) & F_HOME != 0
}

static PASSES: AtomicU64 = AtomicU64::new(0);
static CALLS: AtomicU64 = AtomicU64::new(0);
static WAKES: AtomicU64 = AtomicU64::new(0);

pub fn entered(now: u64) {
    if present() {
        set64(W_ENTER_NS, now);
        set(W_STATE, 1);
    }
}
pub fn state(s: u32, now: u64) {
    if present() {
        set(W_STATE, s);
        match s {
            2 => set64(W_HEAP_NS, now),
            3 => set64(W_READY_NS, now),
            _ => {}
        }
    }
}
pub fn seeded(now: u64) {
    if present() {
        set64(W_SEEDED_NS, now);
    }
}
pub fn served() {
    CALLS.fetch_add(1, Relaxed);
}
pub fn woke() {
    WAKES.fetch_add(1, Relaxed);
}
/// Once a pass of the serve loop: publish the counters.
pub fn pass(now: u64, apps: usize) {
    if !present() {
        return;
    }
    let p = PASSES.fetch_add(1, Relaxed) + 1;
    set64(W_PASSES, p);
    set64(W_CALLS, CALLS.load(Relaxed));
    set64(W_WAKES, WAKES.load(Relaxed));
    set64(W_NOW_NS, now);
    set(W_APPS, apps as u32);
}

fn nonzero_pages(start: usize, end: usize) -> u32 {
    let mut n = 0;
    let mut at = start & !0xfff;
    while at < end {
        let words = unsafe { core::slice::from_raw_parts(at as *const u64, 512) };
        if words.iter().any(|&w| w != 0) {
            n += 1;
        }
        at += 0x1000;
    }
    n
}

/// The non-zero pages of what this runtime maps privately, written at W_SCAN.
pub fn scan(heap_used: usize, heap_total: usize) -> String {
    let t = super::sys::now_ns();
    let heap = nonzero_pages(super::sys::POOL_VA, super::sys::POOL_VA + super::sys::HEAP_PAGES * super::sys::PAGE);
    // supervisor.c OPEN_SURFACE_VA, SURFACE_STEP, SURFACE_BYTES.
    let surface_bytes = 720 * 1600 * 4 + 4096;
    let surfaces = nonzero_pages(0x0800_0000, 0x0800_0000 + surface_bytes) + nonzero_pages(0x0880_0000, 0x0880_0000 + surface_bytes);
    let top = get(W_STACK_TOP) as usize;
    let stack = nonzero_pages(top - get(W_STACK_PAGES) as usize * 0x1000, top);
    let (code_end, data_end, image_end) = (get(W_CODE_END) as usize, get(W_DATA_END) as usize, get(W_IMAGE_END) as usize);
    let data = nonzero_pages(code_end, data_end);
    let bss = nonzero_pages(data_end, image_end);
    let us = (super::sys::now_ns() - t) / 1000;
    let words = [heap, (heap_used >> 10) as u32, surfaces, stack, data, bss, us as u32, (heap_total >> 10) as u32];
    for (i, w) in words.iter().enumerate() {
        set(W_SCAN + i, *w);
    }
    alloc::format!(
        "meas: scan heap_touched_pages={} heap_used_kib={} heap_kib={} surface_touched_pages={} stack_touched_pages={} data_touched_pages={} bss_touched_pages={} scan_us={}",
        heap, heap_used >> 10, heap_total >> 10, surfaces, stack, data, bss, us
    )
}

/// The paths the harness asked to launch (one per line).
pub fn paths() -> alloc::vec::Vec<String> {
    let mut bytes = [0u8; PATHS_BYTES];
    for (i, b) in bytes.iter_mut().enumerate() {
        *b = unsafe { (CONFIG as *const u8).add(W_PATHS * 4 + i).read_volatile() };
    }
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(PATHS_BYTES);
    core::str::from_utf8(&bytes[..end]).unwrap_or("").lines().map(|l| String::from(l.trim())).filter(|l| !l.is_empty()).collect()
}

static BENCHING: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

impl super::Runtime {
    /// Once a pass of the serve loop (mod.rs `run`): the counters, and what
    /// the harness asked for.
    pub fn measure_tick(&mut self, now: u64) {
        if !present() {
            return;
        }
        pass(now, self.apps.iter().filter(|a| a.is_some()).count());
        let seq = get(W_LAUNCH_SEQ);
        if seq != get(W_LAUNCH_ACK) {
            set64(W_LAUNCH_NS, now);
            let mut result = 0x8000_0000u32;
            for (n, path) in paths().iter().enumerate() {
                let t = super::sys::now_ns();
                match self.launch(path, &[], None) {
                    Ok(i) => {
                        if n == 0 {
                            self.set_foreground(Some(i));
                            result = i as u32;
                        }
                        crate::log!("meas: launched {} as app {} in {} us", path, i, (super::sys::now_ns() - t) / 1000);
                    }
                    Err(e) => crate::log!("meas: launch {} failed: {}", path, e),
                }
            }
            set(W_LAUNCH_RESULT, result);
            set(W_LAUNCH_ACK, seq);
        }
        let seq = get(W_SCAN_SEQ);
        if seq != get(W_SCAN_ACK) {
            let (_, free) = super::heap::HEAP.stats();
            let total = super::heap::HEAP.total();
            set(W_HEAP_USED_KIB, ((total - free) >> 10) as u32);
            set(W_HEAP_TOTAL_KIB, (total >> 10) as u32);
            set(W_POOL_FREE, self.pool.available() as u32);
            let line = scan(total - free, total);
            crate::log!("{} pool_free_pages={} apps={}", line, self.pool.available(), get(W_APPS));
            set(W_SCAN_ACK, seq);
        }
        let seq = get(W_BENCH_SEQ);
        if seq != get(W_BENCH_ACK) {
            // Ten drags of 600 pixels up the middle of the app in front.
            self.frames.report(now);
            self.frames.bench = Some(super::frames::Bench { x: 360, y: 1300, dy: -600, step: 0, left: 10, next_ns: now + 300_000_000, pressed: false, release: false });
            BENCHING.store(true, Relaxed);
            set(W_BENCH_ACK, seq);
        } else if BENCHING.load(Relaxed) && self.frames.bench.is_none() {
            BENCHING.store(false, Relaxed);
            let report = self.frames.report(now);
            crate::log!("meas: frames {}", report.trim_end());
        }
    }
}
