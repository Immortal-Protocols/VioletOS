//! Private sampler for the single-threaded G Play GPU service. Keep counters
//! entirely outside the command and client pages. A dispatch minus its waits
//! still includes preemption and IPC, so it is an upper bound on compute time.
use super::{dram_w32, dram_w32_raw, dsb_sy, ticks, ticks_per_ms, HANDOFF_PA};

const BASE: u32 = HANDOFF_PA + 0x340;
const _: () = assert!(super::gpu_rate::OFFSET + super::gpu_rate::WORDS as u32 * 4 <= BASE - HANDOFF_PA);
const _: () = assert!(BASE + 34 * 4 <= HANDOFF_PA + 4096);
// Legacy nine totals, then six condition buckets: fence/TLB/idle/ring/halt/delay.
// Each bucket is waits, slept ticks, IRQ wakes, timer wakes. Counts wrap u32.
static mut TOTALS: [u32; 33] = [0; 33];
static mut SERIAL: u32 = 0;

pub fn start() -> u32 {
    unsafe { ticks() }
}

pub fn wait(cap: u32, condition: usize) -> u32 {
    let begin = start();
    let badge = unsafe { super::worker_wait_badge(cap) };
    let dt = start().wrapping_sub(begin);
    // Only this service thread writes TOTALS. The IRQ arrives as a notification.
    unsafe {
        TOTALS[2] = TOTALS[2].wrapping_add(dt);
        TOTALS[3] = TOTALS[3].wrapping_add(1);
        let base = 9 + condition * 4;
        TOTALS[base] = TOTALS[base].wrapping_add(1);
        TOTALS[base + 1] = TOTALS[base + 1].wrapping_add(dt);
        if badge & super::GPU_IRQ_BADGE != 0 {
            TOTALS[4] = TOTALS[4].wrapping_add(1);
            TOTALS[base + 2] = TOTALS[base + 2].wrapping_add(1);
        }
        if badge & (1 << 25) != 0 {
            TOTALS[5] = TOTALS[5].wrapping_add(1);
            TOTALS[base + 3] = TOTALS[base + 3].wrapping_add(1);
        }
    }
    badge
}

pub fn finish(started: u32, draw: bool, present: bool) {
    let dt = start().wrapping_sub(started);
    unsafe {
        TOTALS[0] = TOTALS[0].wrapping_add(1);
        TOTALS[1] = TOTALS[1].wrapping_add(dt);
        if draw { TOTALS[6] = TOTALS[6].wrapping_add(dt); }
        if present { TOTALS[7] = TOTALS[7].wrapping_add(dt); }
        TOTALS[8] = ticks_per_ms;
        if !present && !draw && TOTALS[0] % 128 != 0 { return; }
    }
    publish();
}

/// A retired mesh draw, in place of `finish` for the call that started it:
/// `total` from that call to retirement, `sleep` from the kick to the fence.
/// Other calls are served meanwhile, so svc_ticks may count that time twice.
pub fn flight(total: u32, sleep: u32, [wakes, irq, timer]: [u32; 3]) {
    unsafe {
        for (n, v) in [(0, 1), (1, total), (2, sleep), (3, wakes), (4, irq), (5, timer), (6, total),
                       (9, wakes), (10, sleep), (11, irq), (12, timer)] {
            TOTALS[n] = TOTALS[n].wrapping_add(v);
        }
        TOTALS[8] = ticks_per_ms;
    }
    publish();
}

fn publish() {
    unsafe {
        SERIAL = SERIAL.wrapping_add(2);
        dram_w32(BASE, SERIAL | 1);
        for (n, value) in TOTALS.into_iter().enumerate() {
            dram_w32_raw(BASE + (n as u32 + 1) * 4, value);
        }
        dsb_sy();
        dram_w32(BASE, SERIAL);
    }
}
