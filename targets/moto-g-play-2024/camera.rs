//! Bare-metal Qualcomm Khaje (SM6225) rear 50MP S5KJNS camera driver for Moto G Play 2024.
//!
//! Pipeline:
//!   S5KJNS (slot 0, CCI0 sid 0x56, chip ID 0x38ee, Mode 2: 2040x1148 MIPI RAW10 4-lane)
//!   -> CSIPHY0 (0x05c52000, v1.2.1 4-lane D-PHY, settle_cnt=24)
//!   -> TFE_CSID0 (0x05c6e000, RDI0, DT=0x2b, VC=0, phy_sel=1)
//!   -> TFE0 Bus Client 7 RDI0 Write Master (0x05c70300, IOVA 0x20000000 via SMMU SID 0x400)
//!   -> DMA_VA (0x0b400000; PA 0xf0400000, of which the SMMU maps 10 MiB: camera_dma.rs)
//!   -> 2x2 Bayer decimation -> 1020x574 RAW8 into services/camera WINDOW (0x0b000000 + offset).
#[path = "s5kjns_tables.rs"]
mod tables;
#[path = "ov08f_tables.rs"]
mod front_tables;

#[path = "camera_dma.rs"]
mod camera_dma;

use crate::process::{Format, BAYER_BGGR, BAYER_GBRG, FORMAT_RAW8, WINDOW};
use core::ptr::{read_volatile, write_volatile};

extern "C" {
    fn page_invalidate(cap: u32, start: u32, end: u32) -> i32;
}

// Virtual addresses mapped by fogona_supervisor.h into CAMERA.
const GPIO_VDIG: usize = 0x0900_0000; // GPIO 65 (0x00541000)
const GPIO_RESET: usize = 0x0900_1000; // GPIO 18 (0x00d12000)
const GPIO_MCLK: usize = 0x0900_2000; // GPIO 20 (0x00d14000)
const GPIO_SDA: usize = 0x0900_3000; // GPIO 22 (0x00d16000)
const GPIO_SCL: usize = 0x0900_4000; // GPIO 23 (0x00d17000)
const GPIO_VIO: usize = 0x0900_5000; // GPIO 25 (0x00d19000)
const GPIO_VANA: usize = 0x0900_6000; // GPIO 36 (0x00d24000)
const GPIO_VAF: usize = 0x0900_e000; // GPIO 26 (0x00d1a000, camera_ldo_50m_afvdd)

const GCC_GPLL9: usize = 0x0900_7000; // 0x01409000
const GCC_MCLK0: usize = 0x0900_8000; // 0x01451000 (RCG 0x00, CBCR 0x18)
const GCC_TFE0: usize = 0x0900_9000; // 0x01452000 (TFE0 RCG 0x04/CBCR 0x1c, CPHY RCG 0x64/CBCR 0x7c, CPHY0 0x88, CSID0 RCG 0x94/CBCR 0xac)
const GCC_CCI0: usize = 0x0900_a000; // 0x01456000 (RCG 0x00, CBCR 0x18)
const GCC_TOP: usize = 0x0900_b000; // 0x01458000 (GDSC 0x04, AHB RCG 0x10/CBCR 0x28, AXI RCG 0x2c/CBCR 0x44)
const GCC_PHYTIMER: usize = 0x0900_c000; // 0x01459000 (CSI0PHYTIMER RCG 0x00, CBCR 0x18)
const GCC_MM_AHB: usize = 0x0900_d000; // 0x01417000 (GCC_CAMERA_AHB_CLK at +0x08)

const CCI0: usize = 0x0901_0000; // 0x05c1b000
const CSIPHY0: usize = 0x0901_2000; // 0x05c52000 (2 pages)
const TFE0: usize = 0x0901_4000; // 0x05c6e000 (5 pages: CSID0 +0x0000, TFE0 +0x1000, WM7 RDI0 +0x2300)
const PPI0: usize = 0x0901_9000; // 0x05cb3000 (CSID PPI0 bridge; PPI2 is +0x400)
const PPI2: usize = 0x0901_9400; // 0x05cb3400 (CSID PPI2 bridge for front CSIPHY2)
const GPIO_VANA1: usize = 0x0901_b000; // GPIO 68 (0x00544000: camera_ldo_8m_avdd)
const GPIO_RESET1: usize = 0x0901_c000; // GPIO 19 (0x00d13000: CAM_RESET1)
const GPIO_MCLK1: usize = 0x0901_d000; // GPIO 21 (0x00d15000: CAMIF_MCLK1)
const GPIO_SDA1: usize = 0x0901_e000; // GPIO 29 (0x00d1d000: CCI_I2C_DATA1)
const GPIO_SCL1: usize = 0x0901_f000; // GPIO 30 (0x00d1e000: CCI_I2C_CLK1)
const CSIPHY2: usize = 0x0902_0000; // 0x05c56000 (2 pages, front 2-lane D-PHY)

const DMA_VA: usize = 0x0b40_0000; // 12 MiB cacheable TFE0 RDI0 DMA buffer (PA 0xf0400000..0xf0ffffff)
const DMA_IOVA: u32 = camera_dma::IOVA; // SMMU stream 0x400: camera_dma::BYTES from here

const RAW_W: usize = 2040;
const RAW_H: usize = 1148;
const RAW_STRIDE: usize = 2560; // 16-byte aligned line stride for TFE0 WM7 line-based mode (2040*10/8 = 2550 -> 2560)
const OUT_W: u32 = 1020;
const OUT_H: u32 = 574;

const FRONT_RAW_W: usize = 3264;
const FRONT_RAW_H: usize = 2448;
const FRONT_RAW_STRIDE: usize = 4080; // 3264 * 10 / 8 = 4080 (16-byte aligned)
const FRONT_OUT_W: u32 = 816;
const FRONT_OUT_H: u32 = 612;

const SENSOR_SID: u32 = 0x56; // 7-bit I2C address (0xac >> 1)
const SENSOR_ID: u32 = 0x38ee;
const FRONT_SID: u32 = 0x10; // OV08F10 7-bit I2C address (0x20 >> 1)
const FRONT_ID: u32 = 0x0846;

// Each frame lands inside the SMMU's window: the write master has no other.
const _: () = assert!(RAW_STRIDE * RAW_H <= camera_dma::BYTES);
const _: () = assert!(FRONT_RAW_STRIDE * FRONT_RAW_H <= camera_dma::BYTES);
const _: () = assert!(camera_dma::PA == 0xf040_0000 && camera_dma::REGION_BYTES == 0xc0_0000);

static mut ARMED_OFFSET: usize = 0;
static mut STREAMING: bool = false;
static mut ACTIVE_FRONT: bool = false;
static mut LAST_FRAME_TICKS: u64 = 0;

// Hardware 3A (AE + CDAF) state updated inside frame_done().
static mut FRAME_COUNT: u32 = 0;
static mut AE_EV: i32 = 520; // 0..=1000 (0..600 = shutter 0.1ms..33ms, 600..1000 = analog gain 1x..12x)
static mut AE_LAST_LUMA: u32 = 100;

static mut VCM_OK: bool = false;
static mut AF_STATE: u8 = 0; // 0 = coarse sweep, 1 = fine sweep, 2 = locked
static mut AF_STEP_IDX: usize = 0;
static mut AF_WAIT_FRAMES: u8 = 0;
static mut AF_CUR_DAC: u16 = 250;
static mut AF_BEST_DAC: u16 = 250;
static mut AF_BEST_SCORE: u64 = 0;
static mut AF_LOCKED_SCORE: u64 = 0;
static mut AF_DRIFT_COUNT: u8 = 0;
static mut AF_FINE_BASE: i32 = 250;

#[inline]
fn rd(addr: usize) -> u32 {
    unsafe { read_volatile(addr as *const u32) }
}
#[inline]
fn wr(addr: usize, val: u32) {
    unsafe {
        write_volatile(addr as *mut u32, val);
        core::arch::asm!("dsb sy", options(nostack, preserves_flags));
    }
}
#[inline]
fn rmw(addr: usize, mask: u32, val: u32) {
    wr(addr, (rd(addr) & !mask) | (val & mask));
}

fn ticks() -> u64 {
    // Cortex-A73 Erratum 858921 (SM6225 BIG core 2).
    let (a, b): (u64, u64);
    unsafe {
        core::arch::asm!(
            "mrs {a}, cntvct_el0",
            "mrs {b}, cntvct_el0",
            a = out(reg) a,
            b = out(reg) b,
            options(nostack, preserves_flags)
        )
    };
    if ((a ^ b) >> 32) & 1 != 0 { a } else { b }
}
fn delay_us(us: u32) {
    // 19.2 MHz counter -> ~20 ticks/us
    let wait = (us as u64).saturating_mul(20);
    let start = ticks();
    while ticks().wrapping_sub(start) < wait {}
}
fn delay_ms(ms: u32) {
    delay_us(ms.saturating_mul(1000));
}
fn poll(addr: usize, mask: u32, want: u32, timeout_us: u32) -> bool {
    let wait = (timeout_us as u64).saturating_mul(20);
    let start = ticks();
    loop {
        if rd(addr) & mask == want {
            return true;
        }
        if ticks().wrapping_sub(start) >= wait {
            return false;
        }
    }
}

// ---------- TLMM helpers ----------
fn gpio_set(base: usize, high: bool) {
    rmw(base + 4, 1 << 1, if high { 1 << 1 } else { 0 });
}
fn gpio_dir_out(base: usize, high: bool) {
    gpio_set(base, high);
    rmw(base, 1 << 9, 1 << 9);
}
fn gpio_dir_in(base: usize) {
    rmw(base, 1 << 9, 0);
}
fn pin_state(base: usize, v: u32) {
    rmw(base, 0xf << 2, v);
    rmw(base, 0x3 | (0x7 << 6), v);
}

// ---------- GCC / GPLL9 / GDSC ----------
fn gdsc_on() -> bool {
    rmw(GCC_TOP + 0x04, 1, 0);
    delay_us(1);
    poll(GCC_TOP + 0x04, 1 << 31, 1 << 31, 5000)
}
fn gdsc_off() {
    rmw(GCC_TOP + 0x04, 1, 1);
    delay_us(10);
    let _ = poll(GCC_TOP + 0x04, 1 << 31, 0, 5000);
}
fn branch(cbcr: usize, on: bool) -> bool {
    rmw(cbcr, 1, if on { 1 } else { 0 });
    poll(cbcr, 1 << 31, if on { 0 } else { 1 << 31 }, 2000)
}
fn rcg_configure(cmd: usize, cfg: u32, mnd: Option<(u32, u32, u32)>) -> bool {
    if let Some((m, n, d)) = mnd {
        rmw(cmd + 0x08, 0xff, m);
        rmw(cmd + 0x0c, 0xff, n);
        rmw(cmd + 0x10, 0xff, d);
    }
    rmw(cmd + 0x04, 0x10_371f, cfg);
    rmw(cmd, 1, 1);
    poll(cmd, 1, 0, 2000)
}
fn zonda_enable() -> bool {
    // Configure GPLL9 if not already locked.
    if rd(GCC_GPLL9) & (1 << 31) == 0 {
        wr(GCC_GPLL9 + 0x04, 0x4b);
        wr(GCC_GPLL9 + 0x10, 0x0820_0800);
        wr(GCC_GPLL9 + 0x14, 0x0502_2011);
        wr(GCC_GPLL9 + 0x18, 0x0800_0000);
        wr(GCC_GPLL9 + 0x0c, 0x301);
        rmw(GCC_GPLL9, 1 << 1, 0);
        rmw(GCC_GPLL9, 1 << 0, 0);
        wr(GCC_GPLL9 + 0x28, 0);
        rmw(GCC_GPLL9, 1 << 2, 1 << 2);
        rmw(GCC_GPLL9, 1 << 1, 1 << 1);
        delay_us(1);
        rmw(GCC_GPLL9, 1 << 2, 1 << 2);
        wr(GCC_GPLL9 + 0x28, 1);
        let cfa = rd(GCC_GPLL9 + 0x1c) & (1 << 16) != 0;
        let lock_bit = if cfa { 1 << 29 } else { 1 << 31 };
        if !poll(GCC_GPLL9, lock_bit, lock_bit, 2000) {
            return false;
        }
        rmw(GCC_GPLL9 + 0x0c, 0xf, 0xf);
        rmw(GCC_GPLL9, 1, 1);
    }
    true
}

// ---------- CCI0 Master 0 Queue 1 ----------
const CCI_RESET_CMD: usize = 0x004;
const CCI_QUEUE_START: usize = 0x008;
const CCI_HALT_REQ: usize = 0x034;
const CCI_M0_SCL: usize = 0x100;
const CCI_M0_READ_DATA: usize = 0x118;
const CCI_M0_READ_BUF_LEVEL: usize = 0x11c;
const CCI_M0_RD_THRESHOLD: usize = 0x120;
const CCI_M1_RD_THRESHOLD: usize = 0x220;
const CCI_M0_Q1_EXEC: usize = 0x400;
const CCI_M0_Q1_CUR: usize = 0x404;
const CCI_M0_Q1_LOAD: usize = 0x410;
const CCI_IRQ_GLOBAL_CLEAR: usize = 0xc00;
const CCI_IRQ_MASK_0: usize = 0xc04;
const CCI_IRQ_CLEAR_0: usize = 0xc08;
const CCI_IRQ_STATUS_0: usize = 0xc0c;
const CCI_IRQ_MASK_1: usize = 0xc10;
const CCI_IRQ_CLEAR_1: usize = 0xc14;
const CCI_IRQ_STATUS_1: usize = 0xc18;

const CCI_RST_DONE: u32 = 0x0100_0000;
const CCI_M0_HALT_ACK: u32 = 0x0200_0000;
const CCI_M0_RD_DONE: u32 = 0x0000_0001;
const CCI_M0_Q1_REPORT: u32 = 0x0000_0100;
const CCI_M0_ERROR: u32 = 0x1800_0ee6;

fn cci_ack() {
    let s0 = rd(CCI0 + CCI_IRQ_STATUS_0);
    let s1 = rd(CCI0 + CCI_IRQ_STATUS_1);
    wr(CCI0 + CCI_IRQ_CLEAR_0, s0);
    wr(CCI0 + CCI_IRQ_CLEAR_1, s1);
    wr(CCI0 + CCI_IRQ_GLOBAL_CLEAR, 1);
}

fn cci_recover() -> bool {
    cci_ack();
    wr(CCI0 + CCI_HALT_REQ, 1);
    let _ = poll(CCI0 + CCI_IRQ_STATUS_0, CCI_M0_HALT_ACK, CCI_M0_HALT_ACK, 100_000);
    cci_ack();
    wr(CCI0 + CCI_RESET_CMD, 0x3f1);
    if !poll(CCI0 + CCI_IRQ_STATUS_0, CCI_RST_DONE, CCI_RST_DONE, 200_000) {
        return false;
    }
    cci_ack();
    true
}

fn cci_init() -> bool {
    let ver = rd(CCI0);
    wr(CCI0 + CCI_RESET_CMD, 0x0f73_f3f7);
    wr(CCI0 + CCI_RESET_CMD, 1);
    if !poll(CCI0 + CCI_IRQ_STATUS_0, CCI_RST_DONE, CCI_RST_DONE, 500_000) {
        return false;
    }
    cci_ack();
    wr(CCI0 + CCI_IRQ_MASK_0, 0x7fff_7ff7);
    wr(CCI0 + CCI_IRQ_CLEAR_0, 0x7fff_7ff7);
    wr(CCI0 + CCI_IRQ_MASK_1, 0x0011_0000);
    wr(CCI0 + CCI_IRQ_CLEAR_1, 0x0011_0000);
    wr(CCI0 + CCI_IRQ_GLOBAL_CLEAR, 1);
    if ver != 0x1002_0009 {
        wr(CCI0 + CCI_M0_RD_THRESHOLD, 0x30);
        wr(CCI0 + CCI_M1_RD_THRESHOLD, 0x30);
    }
    // Start at I2C_FAST_PLUS (1 MHz) for fast S5KJNS table upload (~0.35s);
    // switched to 400 kHz I2C_FAST after stream-on for GT9764BA VCM compatibility.
    wr(CCI0 + CCI_M0_SCL + 0x00, 0x0010_0016);
    wr(CCI0 + CCI_M0_SCL + 0x04, 0x0011_0012);
    wr(CCI0 + CCI_M0_SCL + 0x08, 0x0010_000f);
    wr(CCI0 + CCI_M0_SCL + 0x0c, 0x0000_0018);
    wr(CCI0 + CCI_M0_SCL + 0x10, 0x0000_0033);
    true
}

fn cci_set_fast_400k() {
    wr(CCI0 + CCI_M0_SCL + 0x00, 0x0026_0038);
    wr(CCI0 + CCI_M0_SCL + 0x04, 0x0028_0028);
    wr(CCI0 + CCI_M0_SCL + 0x08, 0x0016_0023);
    wr(CCI0 + CCI_M0_SCL + 0x0c, 0x0000_003e);
    wr(CCI0 + CCI_M0_SCL + 0x10, 0x0000_0063);
}

fn cci_read16(sid: u32, addr: u16) -> Option<u16> {
    if rd(CCI0 + CCI_M0_Q1_CUR) != 0 {
        let _ = cci_recover();
    }
    let w = 0xbu32 | (2 << 4) | (((addr >> 8) as u32) << 8) | (((addr & 0xff) as u32) << 16);
    let words = [0x1 | (sid << 4) | (3 << 16), 0x6, w, 0xa | (2 << 4), 0x7];
    for word in words {
        wr(CCI0 + CCI_M0_Q1_LOAD, word);
    }
    wr(CCI0 + CCI_M0_Q1_EXEC, rd(CCI0 + CCI_M0_Q1_CUR));
    wr(CCI0 + CCI_QUEUE_START, 0x2);
    let wait = 200_000u64 * 20;
    let start = ticks();
    let mut s0;
    loop {
        s0 = rd(CCI0 + CCI_IRQ_STATUS_0);
        if s0 & (CCI_M0_RD_DONE | CCI_M0_ERROR) != 0 {
            break;
        }
        if ticks().wrapping_sub(start) >= wait {
            let _ = cci_recover();
            return None;
        }
    }
    if s0 & CCI_M0_ERROR != 0 || rd(CCI0 + CCI_M0_READ_BUF_LEVEL) != 1 {
        let _ = cci_recover();
        return None;
    }
    let d = rd(CCI0 + CCI_M0_READ_DATA);
    cci_ack();
    Some((((d >> 8) & 0xff) << 8 | ((d >> 16) & 0xff)) as u16)
}

fn cci_write(sid: u32, addr: u16, data: u16, data_bytes: u8) -> bool {
    if rd(CCI0 + CCI_M0_Q1_CUR) != 0 {
        let _ = cci_recover();
    }
    let a_hi = (addr >> 8) as u32;
    let a_lo = (addr & 0xff) as u32;
    wr(CCI0 + CCI_M0_Q1_LOAD, 0x1 | (sid << 4) | (3 << 16));
    wr(CCI0 + CCI_M0_Q1_LOAD, 0x6);
    if data_bytes == 1 {
        let b2 = (data & 0xff) as u32;
        wr(CCI0 + CCI_M0_Q1_LOAD, 0x9 | (3 << 4) | (a_hi << 8) | (a_lo << 16) | (b2 << 24));
    } else {
        let b2 = (data >> 8) as u32;
        let b3 = (data & 0xff) as u32;
        wr(CCI0 + CCI_M0_Q1_LOAD, 0x9 | (4 << 4) | (a_hi << 8) | (a_lo << 16) | (b2 << 24));
        wr(CCI0 + CCI_M0_Q1_LOAD, b3);
    }
    wr(CCI0 + CCI_M0_Q1_LOAD, 0x7); // UNLOCK
    wr(CCI0 + CCI_M0_Q1_LOAD, 0x8 | (1 << 8)); // REPORT_CMD (opcode 8, irq_en = bit 8)
    wr(CCI0 + CCI_M0_Q1_EXEC, rd(CCI0 + CCI_M0_Q1_CUR));
    wr(CCI0 + CCI_QUEUE_START, 0x2);
    let wait = 100_000u64 * 20;
    let start = ticks();
    loop {
        let s0 = rd(CCI0 + CCI_IRQ_STATUS_0);
        if s0 & CCI_M0_ERROR != 0 {
            let _ = cci_recover();
            return false;
        }
        if s0 & CCI_M0_Q1_REPORT != 0 {
            cci_ack();
            return true;
        }
        if ticks().wrapping_sub(start) >= wait {
            let _ = cci_recover();
            return false;
        }
    }
}

fn cci_write_a8d8(sid: u32, reg: u8, val: u8) -> bool {
    if rd(CCI0 + CCI_M0_Q1_CUR) != 0 {
        let _ = cci_recover();
    }
    wr(CCI0 + CCI_M0_Q1_LOAD, 0x1 | (sid << 4) | (3 << 16));
    wr(CCI0 + CCI_M0_Q1_LOAD, 0x6);
    wr(CCI0 + CCI_M0_Q1_LOAD, 0x9 | (2 << 4) | ((reg as u32) << 8) | ((val as u32) << 16));
    wr(CCI0 + CCI_M0_Q1_LOAD, 0x7); // UNLOCK
    wr(CCI0 + CCI_M0_Q1_LOAD, 0x8 | (1 << 8)); // REPORT_CMD
    wr(CCI0 + CCI_M0_Q1_EXEC, rd(CCI0 + CCI_M0_Q1_CUR));
    wr(CCI0 + CCI_QUEUE_START, 0x2);
    let wait = 100_000u64 * 20;
    let start = ticks();
    loop {
        let s0 = rd(CCI0 + CCI_IRQ_STATUS_0);
        if s0 & CCI_M0_ERROR != 0 {
            let _ = cci_recover();
            return false;
        }
        if s0 & CCI_M0_Q1_REPORT != 0 {
            cci_ack();
            return true;
        }
        if ticks().wrapping_sub(start) >= wait {
            let _ = cci_recover();
            return false;
        }
    }
}

fn cci_write_a8d16(sid: u32, reg: u8, val: u16) -> bool {
    if rd(CCI0 + CCI_M0_Q1_CUR) != 0 {
        let _ = cci_recover();
    }
    let hi = ((val >> 8) & 0xff) as u32;
    let lo = (val & 0xff) as u32;
    wr(CCI0 + CCI_M0_Q1_LOAD, 0x1 | (sid << 4) | (3 << 16));
    wr(CCI0 + CCI_M0_Q1_LOAD, 0x6);
    wr(CCI0 + CCI_M0_Q1_LOAD, 0x9 | (3 << 4) | ((reg as u32) << 8) | (hi << 16) | (lo << 24));
    wr(CCI0 + CCI_M0_Q1_LOAD, 0x7); // UNLOCK
    wr(CCI0 + CCI_M0_Q1_LOAD, 0x8 | (1 << 8)); // REPORT_CMD
    wr(CCI0 + CCI_M0_Q1_EXEC, rd(CCI0 + CCI_M0_Q1_CUR));
    wr(CCI0 + CCI_QUEUE_START, 0x2);
    let wait = 100_000u64 * 20;
    let start = ticks();
    loop {
        let s0 = rd(CCI0 + CCI_IRQ_STATUS_0);
        if s0 & CCI_M0_ERROR != 0 {
            let _ = cci_recover();
            return false;
        }
        if s0 & CCI_M0_Q1_REPORT != 0 {
            cci_ack();
            return true;
        }
        if ticks().wrapping_sub(start) >= wait {
            let _ = cci_recover();
            return false;
        }
    }
}

const VCM_SID: u32 = 0x0c; // GT9764BA (8-bit 0x18)

/// GT9764BA requires a single 3-byte I2C burst write [0x03, dac_hi, dac_lo] (addr_type=1, data_type=2).
fn vcm_set_dac(dac: u16) -> bool {
    cci_write_a8d16(VCM_SID, 0x03, dac.min(1023))
}

/// Power on GT9764BA VCM actuator (GPIO 26 AFVDD, CCI0 7-bit 0x0c at 400 kHz) and start CDAF sweep.
fn vcm_init() {
    cci_set_fast_400k();
    pin_state(GPIO_VAF, 0x0);
    gpio_dir_out(GPIO_VAF, true);
    delay_ms(12);
    let _ = cci_write_a8d8(VCM_SID, 0x02, 0x01); // soft power-down reset
    delay_ms(1);
    let _ = cci_write_a8d8(VCM_SID, 0x02, 0x00); // active
    delay_ms(1);
    let ok = cci_write_a8d8(VCM_SID, 0x02, 0x02) // ringing control ON
        && cci_write_a8d8(VCM_SID, 0x06, 0x62) // Motorola GT9764BA SAC mode
        && cci_write_a8d8(VCM_SID, 0x07, 0x01) // Motorola GT9764BA prescaler
        && vcm_set_dac(220);
    unsafe {
        VCM_OK = ok;
        AF_STATE = 0;
        AF_STEP_IDX = 0;
        AF_WAIT_FRAMES = 14; // let AE settle before CDAF sweep begins
        AF_CUR_DAC = 220;
        AF_BEST_DAC = 220;
        AF_BEST_SCORE = 0;
        AF_LOCKED_SCORE = 0;
        AF_DRIFT_COUNT = 0;
    }
    crate::process::shared::set(23, ((ok as u32) << 31) | 220);
}

/// Map AE_EV (0..=1000) to S5KJNS shutter (0x0202) and analog gain (0x0204, up to 32x).
fn apply_hardware_ae(ev: i32) {
    let ev = ev.clamp(0, 1000);
    let (cit, gain) = if ev <= 500 {
        // Quadratic ramp from 0x0018 (~0.1ms sunlight) to 0x1f00 (33ms full frame) at 1x gain.
        let t = ev as u32;
        let cit = (0x0018u32 + (t * t * 0x1ee8) / (500 * 500)).min(0x1f00) as u16;
        (cit, 0x0020u16)
    } else {
        // Max 33ms shutter + analog gain ramp from 1x (0x0020) to 32x (0x0400).
        let g = (ev - 500) as u32;
        let gain = (0x0020u32 + (g * g * 0x03e0) / (500 * 500)).min(0x0400) as u16;
        (0x1f00u16, gain)
    };
    let _ = cci_write(SENSOR_SID, 0x0202, cit, 2);
    let _ = cci_write(SENSOR_SID, 0x0204, gain, 2);
}

// ---------- PM6125 GPIO1: the front sensor's 1.2 V DVDD (camera_ldo_8m_dvdd), through Power ----------
// Power drives the pin (services/power/motor.rs DVDD_PIN): only once the SPMI arbiter's table gives
// PM6125 GPIO1 APID 0x95 alone, set up as Linux does (level low, a digital output, enabled), each
// level read back. (Until 9 December this wrote MODE_CTL 0x90/0x10 and EN_CTL 0x80 on APID 0x94's
// channel, which the table gives PPID 0x062, not GPIO1.) Power's answer is kept on the shared page,
// words DVDD_WORDS.. (the pin's report, motor.rs `Survey::report`) and DVDD_WORDS + 10 (the reply's
// op << 8 | state), for the Open Runtime's log (runtime/open/device.rs `camera`).
const POWER_SLOT: u32 = 6;
pub const DVDD_WORDS: usize = 24;

fn pmic_gpio1_set(high: bool) {
    use crate::protocol::{Message, CAMERA_DVDD, EXECUTE};
    let r = Message::new(EXECUTE, CAMERA_DVDD, u32::from(high)).call(POWER_SLOT);
    let mut report = [0u8; 40];
    report[..32].copy_from_slice(&r.data);
    report[32..].copy_from_slice(&r.tail);
    for (i, w) in report.chunks_exact(4).enumerate() {
        crate::process::shared::set(DVDD_WORDS + i, u32::from_le_bytes([w[0], w[1], w[2], w[3]]));
    }
    crate::process::shared::set(DVDD_WORDS + 10, r.op << 8 | (r.value & 0xff));
}

// ---------- CCI0 Master 1 Queue 1 (Front OV08F10) ----------
const CCI_M1_SCL: usize = 0x200;
const CCI_M1_READ_DATA: usize = 0x218;
const CCI_M1_READ_BUF_LEVEL: usize = 0x21c;
const CCI_M1_Q1_EXEC: usize = 0x600;
const CCI_M1_Q1_CUR: usize = 0x604;
const CCI_M1_Q1_LOAD: usize = 0x610;
const CCI_M1_RD_DONE: u32 = 1 << 12;
const CCI_M1_Q1_REPORT: u32 = 1 << 20;
const CCI_M1_HALT_ACK: u32 = 1 << 26;
const CCI_M1_ERROR: u32 = 0x60ee_6000;

fn cci_m1_recover() -> bool {
    cci_ack();
    wr(CCI0 + CCI_HALT_REQ, 2);
    let _ = poll(CCI0 + CCI_IRQ_STATUS_0, CCI_M1_HALT_ACK, CCI_M1_HALT_ACK, 100_000);
    cci_ack();
    wr(CCI0 + CCI_RESET_CMD, 0x3f1);
    if !poll(CCI0 + CCI_IRQ_STATUS_0, CCI_RST_DONE, CCI_RST_DONE, 200_000) {
        return false;
    }
    cci_ack();
    true
}

fn cci_m1_init_400k() {
    wr(CCI0 + CCI_M1_SCL + 0x00, 0x0026_0038);
    wr(CCI0 + CCI_M1_SCL + 0x04, 0x0028_0028);
    wr(CCI0 + CCI_M1_SCL + 0x08, 0x0016_0023);
    wr(CCI0 + CCI_M1_SCL + 0x0c, 0x0000_003e);
    wr(CCI0 + CCI_M1_SCL + 0x10, 0x0000_0063);
}

fn cci_m1_read8(sid: u32, reg: u8) -> Option<u8> {
    if rd(CCI0 + CCI_M1_Q1_CUR) != 0 {
        let _ = cci_m1_recover();
    }
    let w = 0xbu32 | (1 << 4) | ((reg as u32) << 8);
    let words = [0x1 | (sid << 4) | (3 << 16), 0x6, w, 0xa | (1 << 4), 0x7];
    for word in words {
        wr(CCI0 + CCI_M1_Q1_LOAD, word);
    }
    wr(CCI0 + CCI_M1_Q1_EXEC, rd(CCI0 + CCI_M1_Q1_CUR));
    wr(CCI0 + CCI_QUEUE_START, 0x8); // M1 Q1
    let wait = 200_000u64 * 20;
    let start = ticks();
    let mut s0;
    loop {
        s0 = rd(CCI0 + CCI_IRQ_STATUS_0);
        if s0 & (CCI_M1_RD_DONE | CCI_M1_ERROR) != 0 {
            break;
        }
        if ticks().wrapping_sub(start) >= wait {
            let _ = cci_m1_recover();
            return None;
        }
    }
    if s0 & CCI_M1_ERROR != 0 || rd(CCI0 + CCI_M1_READ_BUF_LEVEL) == 0 {
        let _ = cci_m1_recover();
        return None;
    }
    let d = rd(CCI0 + CCI_M1_READ_DATA);
    cci_ack();
    Some(((d >> 8) & 0xff) as u8)
}

fn cci_m1_write8(sid: u32, reg: u8, val: u8) -> bool {
    if rd(CCI0 + CCI_M1_Q1_CUR) != 0 {
        let _ = cci_m1_recover();
    }
    wr(CCI0 + CCI_M1_Q1_LOAD, 0x1 | (sid << 4) | (3 << 16));
    wr(CCI0 + CCI_M1_Q1_LOAD, 0x6);
    wr(CCI0 + CCI_M1_Q1_LOAD, 0x9 | (2 << 4) | ((reg as u32) << 8) | ((val as u32) << 16));
    wr(CCI0 + CCI_M1_Q1_LOAD, 0x7);
    wr(CCI0 + CCI_M1_Q1_LOAD, 0x8 | (1 << 8));
    wr(CCI0 + CCI_M1_Q1_EXEC, rd(CCI0 + CCI_M1_Q1_CUR));
    wr(CCI0 + CCI_QUEUE_START, 0x8); // M1 Q1
    let wait = 100_000u64 * 20;
    let start = ticks();
    loop {
        let s0 = rd(CCI0 + CCI_IRQ_STATUS_0);
        if s0 & CCI_M1_ERROR != 0 {
            let _ = cci_m1_recover();
            return false;
        }
        if s0 & CCI_M1_Q1_REPORT != 0 {
            cci_ack();
            return true;
        }
        if ticks().wrapping_sub(start) >= wait {
            let _ = cci_m1_recover();
            return false;
        }
    }
}

fn cci_m1_write_table(list: &[front_tables::Reg8]) -> bool {
    for r in list {
        if !cci_m1_write8(FRONT_SID, r.addr, r.data) {
            return false;
        }
        if r.delay_us > 0 {
            delay_us(r.delay_us);
        }
    }
    true
}

fn apply_front_ae(ev: i32) {
    // Exact stock Motorola com.qti.sensor.mot_ov08f.so FillExposureSettings contract:
    //   Page 1 (0xfd=0x01):
    //     0x05, 0x06 = ((vts - 0x9c5) * 2) hi/lo (vts=0x9c5=2501 for 30 FPS -> 0, 0)
    //     0x24       = analog gain (0x10 = 1x .. 0xf8 = 15.5x)
    //     0x02..0x04 = 24-bit (exp_lines * 2) [23:16], [15:8], [7:0] & 0xfe
    //     0x01       = 0x01 (group latch)
    let ev = ev.clamp(0, 1000);
    let (exp_lines, gain) = if ev <= 500 {
        // Shutter ramp from 40 lines (~0.5ms) to 2480 lines (33ms) at 1x gain (0x10).
        let t = ev as u32;
        let lines = (40u32 + (t * t * 2440) / (500 * 500)).min(2480);
        (lines, 0x10u8)
    } else {
        // Max 33ms shutter + OV08F analog gain ramp 1x (0x10) .. 15.5x (0xf8).
        let g = (ev - 500) as u32;
        let gain = (0x10u32 + (g * g * 0xe8) / (500 * 500)).min(0xf8) as u8;
        (2480u32, gain)
    };
    let exp2 = exp_lines * 2;
    let _ = cci_m1_write8(FRONT_SID, 0xfd, 0x01);
    let _ = cci_m1_write8(FRONT_SID, 0x05, 0x00);
    let _ = cci_m1_write8(FRONT_SID, 0x06, 0x00);
    let _ = cci_m1_write8(FRONT_SID, 0x24, gain);
    let _ = cci_m1_write8(FRONT_SID, 0x02, ((exp2 >> 16) & 0xff) as u8);
    let _ = cci_m1_write8(FRONT_SID, 0x03, ((exp2 >> 8) & 0xff) as u8);
    let _ = cci_m1_write8(FRONT_SID, 0x04, (exp2 & 0xfe) as u8);
    let _ = cci_m1_write8(FRONT_SID, 0x01, 0x01);
}

fn csiphy2_start(settle: u32) {
    // Exact qcom,csiphy-v1.2.1 2-lane D-PHY init (matching hardware-proven csiphy0_start,
    // lane_mask = 0x7 -> D0=0x0000, CLK=0x0700, D1=0x0200).
    wr(CSIPHY2 + 0x0800, 0x01);
    delay_us(10);
    wr(CSIPHY2 + 0x0800, 0x00);
    delay_us(10);

    wr(CSIPHY2 + 0x0814, 0x85); // CSIPHY_LANE_ENABLE for 2-lane D-PHY (lane_mask 0x7: D0=bit0, D1=bit2, CLK=bit7)
    wr(CSIPHY2 + 0x0818, 0x01);
    wr(CSIPHY2 + 0x081c, 0x02);
    wr(CSIPHY2 + 0x0800, 0x03);
    delay_ms(1);
    wr(CSIPHY2 + 0x0800, 0x02);

    let lanes: &[(usize, usize, bool)] = &[
        (0x0000, 0x0900, false), // D0
        (0x0700, 0x0c80, true),  // CLK
        (0x0200, 0x0a00, false), // D1
    ];
    for &(base, aux, is_clk) in lanes {
        wr(CSIPHY2 + base + 0x30, 0x00);
        wr(CSIPHY2 + aux + 0x00, 0x05);
        wr(CSIPHY2 + aux + 0x08, 0x10);
        wr(CSIPHY2 + aux + 0x04, 0x00);
        wr(CSIPHY2 + aux + 0x04, 0x07);
        wr(CSIPHY2 + base + 0x04, 0x0c);
        wr(CSIPHY2 + base + 0x2c, 0x01);
        wr(CSIPHY2 + base + 0x34, 0x07);
        wr(CSIPHY2 + base + 0x10, 0x02);
        wr(CSIPHY2 + base + 0x1c, 0x08);
        wr(CSIPHY2 + base + 0x3c, 0xb8);
        wr(CSIPHY2 + base + 0x08, settle);
        wr(CSIPHY2 + base + 0x00, if is_clk { 0x80 } else { 0x8d });
        if is_clk {
            wr(CSIPHY2 + base + 0x0c, 0xa5);
        }
        wr(CSIPHY2 + base + 0x38, if is_clk { 0x1f } else { 0xfe });
        wr(CSIPHY2 + base + 0x14, 0x80);
        if is_clk {
            wr(CSIPHY2 + base + 0x28, 0x04);
        }
        wr(CSIPHY2 + 0x0800, 0x02);
        wr(CSIPHY2 + 0x0884, 0x01);
    }
}

fn tfe0_start_front() {
    wr(TFE0 + 0x0010, 0x1f);
    let _ = poll(TFE0 + 0x0070, 1, 1, 10_000);
    wr(TFE0 + 0x0078, 0xffff_ffff);
    wr(TFE0 + 0x0080, 1);

    // CSI2 RX0: 2 lanes (1), lane_cfg=0x10, D-PHY (0), phy_sel=3 (CSIPHY2; 1=PHY0, 2=PHY1, 3=PHY2)
    let rx_cfg0 = 1u32 | (0x10 << 4) | (3 << 20);
    wr(TFE0 + 0x0100, rx_cfg0);
    wr(TFE0 + 0x0104, (1 << 6) | 1);
    wr(TFE0 + 0x0024, 0x0fff_ffff);

    // Enable PPI2 bridge in D-PHY mode (0x05cb3400)
    wr(PPI2 + 0x007c, 1);
    let _ = poll(PPI2 + 0x0068, 1, 1, 5_000);
    wr(PPI2 + 0x0074, 0xf);
    wr(PPI2 + 0x0078, 1);
    wr(PPI2 + 0x0060, 0x70);

    // CSID0 RDI0: VC=0, DT=0x2b (RAW10), decode_fmt=0xf (MIPI RAW10 pass-through), path_en=bit31
    let rdi_cfg0 = (0u32 << 22) | (0x2bu32 << 16) | (0xfu32 << 12) | (1u32 << 31);
    wr(TFE0 + 0x0300, rdi_cfg0);
    wr(TFE0 + 0x0304, 1);
    wr(TFE0 + 0x03b0, 0x9);
    wr(TFE0 + 0x0308, 0x1);
    wr(TFE0 + 0x0044, 0x3ffff);
    wr(TFE0 + 0x0048, 0xffff_ffff);
    wr(TFE0 + 0x0080, 1);

    // Enable TFE0 RDI0 module (matching hardware-proven tfe0_start)
    wr(TFE0 + 0x1018, 0);
    wr(TFE0 + 0x101c, 0);
    wr(TFE0 + 0x1460, 1);

    // TFE0 Bus Client 7 RDI0 WM: 3264x2448, stride 4080 bytes (510 x 64-bit qwords)
    let wm_width_qwords = (FRONT_RAW_STRIDE / 8) as u32;
    wr(TFE0 + 0x231c, 0x0f);
    wr(TFE0 + 0x2304, DMA_IOVA);
    wr(TFE0 + 0x2308, (FRONT_RAW_STRIDE * FRONT_RAW_H) as u32);
    wr(TFE0 + 0x230c, ((FRONT_RAW_H as u32) << 16) | wm_width_qwords);
    wr(TFE0 + 0x2310, 0);
    wr(TFE0 + 0x2314, FRONT_RAW_STRIDE as u32);
    wr(TFE0 + 0x2318, 0x0a);
    wr(TFE0 + 0x2330, 0);
    wr(TFE0 + 0x2334, 1);
    wr(TFE0 + 0x2338, 0);
    wr(TFE0 + 0x233c, 1);
    wr(TFE0 + 0x2300, 1);
    wr(TFE0 + 0x102c, 0x2);
}

fn start_front() -> Result<Format, u32> {
    for base in [GPIO_VIO, GPIO_VANA1] {
        pin_state(base, 0x0);
        gpio_dir_out(base, false);
    }
    gpio_dir_in(GPIO_MCLK1);
    gpio_dir_out(GPIO_RESET1, false);
    pin_state(GPIO_MCLK1, 0x4);
    pin_state(GPIO_RESET1, 0x0);
    pmic_gpio1_set(false);
    delay_ms(1);

    if !gdsc_on() {
        return Err(1);
    }
    if !zonda_enable() {
        return Err(2);
    }
    // MCLK1 24 MHz (GCC 0x5101c / 0x51034)
    let _ = rcg_configure(GCC_MCLK0 + 0x1c, 0x2501, Some((0x1, 0xf1, 0xf0)));
    if !branch(GCC_MCLK0 + 0x34, true) {
        return Err(5);
    }
    delay_ms(1);
    gpio_set(GPIO_VANA1, true);
    delay_ms(1);
    pmic_gpio1_set(true);
    delay_ms(1);
    gpio_set(GPIO_VIO, true);
    delay_ms(4);
    gpio_set(GPIO_RESET1, true);
    delay_ms(10);

    // Enable CAMSS + CSIPHY2 + CSI2PHYTIMER clocks (exact proven AHB 80 MHz / AXI 150 MHz / CCI0 37.5 MHz)
    let _ = branch(GCC_MM_AHB + 0x08, true);
    let _ = branch(GCC_TOP + 0x28, true);
    let _ = rcg_configure(GCC_TOP + 0x10, 0x10e, None); // AHB 80 MHz
    let _ = rcg_configure(GCC_TOP + 0x2c, 0x203, None); // AXI 150 MHz (GPLL0_OUT_EVEN/2)
    let _ = branch(GCC_TOP + 0x44, true);
    let _ = branch(GCC_TOP + 0x54, true); // NRT AXI
    let _ = branch(GCC_TOP + 0x5c, true); // RT AXI (TFE0 DMA)
    let _ = branch(GCC_CCI0 + 0x18, true);
    let _ = rcg_configure(GCC_CCI0 + 0x00, 0x20f, None); // CCI0 37.5 MHz
    let _ = rcg_configure(GCC_PHYTIMER + 0x38, 0x201, None); // CSI2PHYTIMER 300 MHz
    let _ = branch(GCC_PHYTIMER + 0x50, true);
    let _ = rcg_configure(GCC_TFE0 + 0x64, 0x103, None); // CPHY RX 300 MHz
    let _ = branch(GCC_TFE0 + 0x7c, true);
    let _ = branch(GCC_TFE0 + 0x90, true); // CSIPHY2
    let _ = rcg_configure(GCC_TFE0 + 0x04, 0x103, None); // TFE0 300 MHz
    let _ = branch(GCC_TFE0 + 0x1c, true);
    let _ = rcg_configure(GCC_TFE0 + 0x94, 0x103, None); // TFE0 CSID0 300 MHz
    let _ = branch(GCC_TFE0 + 0xac, true);

    pin_state(GPIO_SDA1, 0x7);
    pin_state(GPIO_SCL1, 0x7);
    if !cci_init() {
        return Err(6);
    }
    cci_m1_init_400k();

    // Probe OV08F10 (sid 0x10, page 0: reg 0x00=0x56, reg 0x01=0x08, reg 0x02=0x46 -> 0x0846)
    let mut id = 0u16;
    for _ in 0..8 {
        if cci_m1_write8(FRONT_SID, 0xfd, 0x00) {
            if let (Some(hi), Some(lo)) = (cci_m1_read8(FRONT_SID, 0x01), cci_m1_read8(FRONT_SID, 0x02)) {
                id = ((hi as u16) << 8) | (lo as u16);
                if id as u32 == FRONT_ID {
                    break;
                }
            }
        }
        delay_ms(3);
    }
    if id as u32 != FRONT_ID {
        return Err(0x20000 | id as u32);
    }

    if !cci_m1_write_table(front_tables::CAM_INIT) {
        return Err(7);
    }
    if !cci_m1_write_table(front_tables::CAM_RES) {
        return Err(8);
    }
    csiphy2_start(24);
    tfe0_start_front();
    if !cci_m1_write_table(front_tables::CAM_STREAM_ON) {
        return Err(9);
    }
    unsafe {
        ACTIVE_FRONT = true;
        STREAMING = true;
        FRAME_COUNT = 0;
        AE_EV = 760;
        VCM_OK = false;
    }
    apply_front_ae(760);
    delay_ms(60);
    // Log WM7 last written addr (top 16 bits) + RX pkts (low 16 bits) into aux
    crate::process::shared::set(23, (rd(TFE0 + 0x2368) & 0xffff_0000) | (rd(TFE0 + 0x0160) & 0xffff));
    Ok(Format {
        width: FRONT_OUT_W,
        height: FRONT_OUT_H,
        stride: FRONT_OUT_W,
        format: FORMAT_RAW8 | BAYER_BGGR,
        sensor: FRONT_ID,
    })
}

fn cci_write_table(list: &[tables::Reg]) -> bool {
    for r in list {
        if !cci_write(SENSOR_SID, r.addr, r.data, r.data_bytes) {
            return false;
        }
        if r.delay_us > 0 {
            delay_us(r.delay_us);
        }
    }
    true
}

// ---------- CSIPHY0 (v1.2.1, 4-lane D-PHY) ----------
fn csiphy0_start(settle: u32) {
    // Software reset CSIPHY0
    wr(CSIPHY0 + 0x0800, 0x01);
    delay_us(10);
    wr(CSIPHY0 + 0x0800, 0x00);
    delay_us(10);

    // Common 2-phase (D-PHY) lane enable & global start BEFORE per-lane config (cam_csiphy_core.c)
    wr(CSIPHY0 + 0x0814, 0xd5); // CSIPHY_LANE_ENABLE for 4-lane D-PHY (lane_mask 0x1f -> 0xd5)
    wr(CSIPHY0 + 0x0818, 0x01);
    wr(CSIPHY0 + 0x081c, 0x02); // CSIPHY_2PH_REGS
    wr(CSIPHY0 + 0x0800, 0x03);
    delay_ms(1);
    wr(CSIPHY0 + 0x0800, 0x02); // CSIPHY_2PH_REGS

    // 4 data lanes (0, 2, 3, 4) + 1 clock lane (1), from cam_csiphy_1_2_1_hwreg.h
    let lanes: &[(usize, usize, bool)] = &[
        (0x0000, 0x0900, false),
        (0x0700, 0x0c80, true), // clock lane
        (0x0200, 0x0a00, false),
        (0x0400, 0x0b00, false),
        (0x0600, 0x0c00, false),
    ];
    for &(base, aux, is_clk) in lanes {
        wr(CSIPHY0 + base + 0x30, 0x00);
        wr(CSIPHY0 + aux + 0x00, 0x05);
        wr(CSIPHY0 + aux + 0x08, 0x10);
        wr(CSIPHY0 + aux + 0x04, 0x00);
        wr(CSIPHY0 + aux + 0x04, 0x07);
        wr(CSIPHY0 + base + 0x04, 0x0c);
        wr(CSIPHY0 + base + 0x2c, 0x01);
        wr(CSIPHY0 + base + 0x34, 0x07);
        wr(CSIPHY0 + base + 0x10, 0x02);
        wr(CSIPHY0 + base + 0x1c, 0x08);
        wr(CSIPHY0 + base + 0x3c, 0xb8);
        wr(CSIPHY0 + base + 0x08, settle);
        wr(CSIPHY0 + base + 0x00, if is_clk { 0x80 } else { 0x8d });
        if is_clk {
            wr(CSIPHY0 + base + 0x0c, 0xa5);
        }
        wr(CSIPHY0 + base + 0x38, if is_clk { 0x1f } else { 0xfe });
        wr(CSIPHY0 + base + 0x14, 0x80);
        if is_clk {
            wr(CSIPHY0 + base + 0x28, 0x04);
        }
        wr(CSIPHY0 + 0x0800, 0x02);
        wr(CSIPHY0 + 0x0884, 0x01);
    }
}

// ---------- TFE_CSID0 + TFE0 RDI0 Write Master ----------
fn tfe0_start() {
    // 1. Reset CSID0
    wr(TFE0 + 0x0010, 0x1f); // csid_rst_strobes = sw_all
    let _ = poll(TFE0 + 0x0070, 1, 1, 10_000);
    wr(TFE0 + 0x0078, 0xffff_ffff);
    wr(TFE0 + 0x0080, 1);

    // 2. Configure CSI2 RX0: 4 lanes (3), lane_cfg=0x3210, D-PHY (0), phy_sel=1 (CSIPHY0)
    let rx_cfg0 = 3u32 | (0x3210 << 4) | (1 << 20);
    wr(TFE0 + 0x0100, rx_cfg0);
    wr(TFE0 + 0x0104, (1 << 6) | 1); // MISR + ECC enable
    wr(TFE0 + 0x0024, 0x0fff_ffff); // csi2_rx_irq_mask

    // 2b. Enable PPI0 bridge in D-PHY mode (0x05cb3000)
    wr(PPI0 + 0x007c, 1); // ppi_rst_cmd
    let _ = poll(PPI0 + 0x0068, 1, 1, 5_000);
    wr(PPI0 + 0x0074, 0xf); // ppi_irq_clear
    wr(PPI0 + 0x0078, 1); // ppi_irq_cmd
    wr(PPI0 + 0x0060, 0x70); // PPI_CFG_CPHY_DLX_EN(0..2), D-PHY sel=0

    // 3. Configure CSID0 RDI0: VC=0, DT=0x2b (RAW10), CID=0, decode_fmt=0xf (MIPI RAW10 pass-through), path_en=bit31
    let rdi_cfg0 = (0u32 << 22) | (0x2bu32 << 16) | (0xfu32 << 12) | (0u32 << 27) | (1u32 << 31);
    wr(TFE0 + 0x0300, rdi_cfg0);
    wr(TFE0 + 0x0304, 1); // TFE_CSID_TIMESTAMP_STB_POST_IRQ
    wr(TFE0 + 0x03b0, 0x9); // overflow detect
    wr(TFE0 + 0x0308, 0x1); // CAM_TFE_CSID_RESUME_AT_FRAME_BOUNDARY = 1
    wr(TFE0 + 0x0044, 0x3ffff); // rdi0_irq_mask_all
    wr(TFE0 + 0x0048, 0xffff_ffff); // clear RDI0 IRQs
    wr(TFE0 + 0x0080, 1);

    // 4. Enable TFE0 RDI0 module
    wr(TFE0 + 0x1018, 0); // core_cgc_ctrl
    wr(TFE0 + 0x101c, 0); // ahb_cgc_ctrl
    wr(TFE0 + 0x1460, 1); // rdi_module_config: enable

    // 5. Configure TFE0 Bus Client 7 (RDI0 Write Master at +0x2300) in exact line-based mode
    let wm_width_qwords = ((RAW_W * 10 + 63) / 64) as u32; // 319 x 64-bit words = 2552 bytes
    wr(TFE0 + 0x231c, 0x0f); // bw_limit
    wr(TFE0 + 0x2304, DMA_IOVA); // image_addr
    wr(TFE0 + 0x2308, (RAW_STRIDE * RAW_H) as u32); // frame_incr
    wr(TFE0 + 0x230c, ((RAW_H as u32) << 16) | wm_width_qwords); // image_cfg_0: height | width_in_64b
    wr(TFE0 + 0x2310, 0); // image_cfg_1: xinit = 0
    wr(TFE0 + 0x2314, RAW_STRIDE as u32); // image_cfg_2: exact 2560-byte line stride
    wr(TFE0 + 0x2318, 0x0a); // packer_cfg = 0xA (MIPI_RAW_10, cam_tfe_bus.c:495)
    wr(TFE0 + 0x2330, 0); // irq_subsample_period
    wr(TFE0 + 0x2334, 1); // irq_subsample_pattern
    wr(TFE0 + 0x2338, 0); // framedrop_period
    wr(TFE0 + 0x233c, 1); // framedrop_pattern (0 drops all frames!)
    wr(TFE0 + 0x2300, 1); // en_cfg = line-based mode + enable

    // 6. Latch RDI0 registers
    wr(TFE0 + 0x102c, 0x2); // reg_update_cmd = RDI0
}

// ---------- Public services/camera/process.rs backend ----------
pub fn init() {}

pub fn set_exposure(level: u32) {
    if unsafe { !STREAMING || ACTIVE_FRONT } {
        return;
    }
    // Map level 0..=255 to S5KJNS coarse_integration_time (0x0202, up to 33ms @ 30fps)
    // and analog gain (0x0204, 1x..16x).
    let cit = (0x0080u32 + level * 30).min(0x1f00) as u16;
    let gain = (0x0020u32 + (level.saturating_sub(140)) * 4).min(0x0200) as u16;
    let _ = cci_write(SENSOR_SID, 0x0202, cit, 2);
    let _ = cci_write(SENSOR_SID, 0x0204, gain, 2);
}

pub fn start(_level: u32) -> Result<Format, u32> {
    if crate::process::shared::get(crate::process::shared::W_FACING) != 0 {
        return start_front();
    }
    unsafe { ACTIVE_FRONT = false };
    // Exact camctl.c hardware-proven sequence first:
    for base in [GPIO_VIO, GPIO_VANA, GPIO_VDIG] {
        pin_state(base, 0x0);
        gpio_dir_out(base, false);
    }
    gpio_dir_in(GPIO_MCLK);
    gpio_dir_out(GPIO_RESET, false);
    pin_state(GPIO_MCLK, 0x4);
    pin_state(GPIO_RESET, 0x0);

    gpio_set(GPIO_RESET, false);
    delay_ms(1);
    if !gdsc_on() {
        return Err(1);
    }
    if !zonda_enable() {
        return Err(2);
    }
    let _ = rcg_configure(GCC_MCLK0 + 0x00, 0x2501, Some((0x1, 0xf1, 0xf0))); // MCLK0 24 MHz
    if !branch(GCC_MCLK0 + 0x18, true) {
        return Err(5);
    }
    delay_ms(1);
    gpio_set(GPIO_VIO, true);
    delay_ms(1);
    gpio_set(GPIO_VDIG, true);
    delay_ms(5);
    gpio_set(GPIO_VANA, true);
    delay_ms(4);
    gpio_set(GPIO_RESET, true);
    delay_ms(17);

    if !branch(GCC_MM_AHB + 0x08, true) {
        return Err(18);
    }
    if !branch(GCC_TOP + 0x28, true) {
        return Err(3);
    }
    let _ = rcg_configure(GCC_TOP + 0x10, 0x10e, None); // AHB 80 MHz
    let _ = rcg_configure(GCC_TOP + 0x2c, 0x203, None); // AXI 150 MHz (GPLL0_OUT_EVEN/2)
    if !branch(GCC_TOP + 0x44, true) {
        return Err(10);
    }
    if !branch(GCC_TOP + 0x54, true) { // NRT AXI
        return Err(11);
    }
    if !branch(GCC_TOP + 0x5c, true) { // RT AXI (TFE0 DMA)
        return Err(12);
    }
    if !branch(GCC_CCI0 + 0x18, true) {
        return Err(4);
    }
    let _ = rcg_configure(GCC_CCI0 + 0x00, 0x20f, None); // CCI0 37.5 MHz
    // CSI0PHYTIMER (stock 300 MHz from GPLL0_EVEN/1 -> cfg 0x201, vendor-0.dts 0x11e1a300)
    let _ = rcg_configure(GCC_PHYTIMER + 0x00, 0x201, None);
    if !branch(GCC_PHYTIMER + 0x18, true) {
        return Err(13);
    }
    // CPHY RX / CPHY0 (300 MHz from GPLL0_OUT_MAIN/2 -> cfg 0x103, parent_map_10)
    let _ = rcg_configure(GCC_TFE0 + 0x64, 0x103, None);
    if !branch(GCC_TFE0 + 0x7c, true) { // tfe_0_cphy_rx_clk
        return Err(14);
    }
    if !branch(GCC_TFE0 + 0x88, true) { // cphy_0_clk
        return Err(15);
    }
    // TFE0 & TFE0_CSID0 (300 MHz from GPLL0_OUT_MAIN/2 -> cfg 0x103, parent_map_5 / parent_map_6)
    let _ = rcg_configure(GCC_TFE0 + 0x04, 0x103, None);
    if !branch(GCC_TFE0 + 0x1c, true) {
        return Err(16);
    }
    let _ = rcg_configure(GCC_TFE0 + 0x94, 0x103, None);
    if !branch(GCC_TFE0 + 0xac, true) {
        return Err(17);
    }
    pin_state(GPIO_SDA, 0x7);
    pin_state(GPIO_SCL, 0x7);

    // 3. CCI0 init & S5KJNS chip ID verification (0x38ee)
    if !cci_init() {
        return Err(6);
    }
    let mut id = 0u16;
    for _ in 0..5 {
        if let Some(v) = cci_read16(SENSOR_SID, 0x0000) {
            id = v;
            if v as u32 == SENSOR_ID {
                break;
            }
        }
        delay_ms(2);
    }
    if id as u32 != SENSOR_ID {
        return Err(0x10000 | id as u32);
    }

    // 4. Program S5KJNS init + Mode 2 (2040x1148 RAW10 4-lane) at 1 MHz CCI0
    if !cci_write_table(tables::CAM_INIT) {
        return Err(7);
    }
    if !cci_write_table(tables::CAM_RES) {
        return Err(8);
    }

    // 5. Start CSIPHY0 + TFE_CSID0 + TFE0 RDI0 Write Master
    csiphy0_start(24);
    tfe0_start();

    // 6. Set 30 FPS frame length (0x0340 = 0x1f40 -> 33ms exposure budget + 25ms clean VBLANK)
    //    and start sensor streaming, then switch CCI0 to 400 kHz and init GT9764BA VCM.
    let _ = cci_write(SENSOR_SID, 0x0340, 0x1f40, 2);
    if !cci_write_table(tables::CAM_STREAM_ON) {
        return Err(9);
    }
    vcm_init();
    unsafe {
        STREAMING = true;
        FRAME_COUNT = 0;
        AE_EV = 640;
    }
    apply_hardware_ae(640);
    // Auto-lock CSIPHY0 settle_cnt at 300 MHz PHYTIMER if 24 doesn't immediately yield packets.
    let mut locked = 24u32;
    for &s in &[24u32, 30, 36, 18, 42] {
        if s != 24 {
            csiphy0_start(s);
            wr(TFE0 + 0x0028, 0x0fff_ffff);
            wr(TFE0 + 0x0048, 0xffff_ffff);
            wr(TFE0 + 0x0080, 1);
            locked = s;
        }
        delay_ms(25);
        if rd(TFE0 + 0x0160) > 0 {
            break;
        }
    }
    crate::process::shared::set(22, (locked << 16) | (cci_read16(SENSOR_SID, 0x0004).unwrap_or(0) as u32));

    Ok(Format {
        width: OUT_W,
        height: OUT_H,
        stride: OUT_W,
        format: FORMAT_RAW8 | BAYER_GBRG,
        sensor: SENSOR_ID,
    })
}

pub fn stop() {
    if unsafe { !STREAMING } {
        return;
    }
    let was_front = unsafe { ACTIVE_FRONT };
    if unsafe { STREAMING } {
        if was_front {
            let _ = cci_m1_write_table(front_tables::CAM_STREAM_OFF);
        } else {
            let _ = cci_write_table(tables::CAM_STREAM_OFF);
        }
        wr(TFE0 + 0x2300, 0);
        wr(TFE0 + 0x102c, 0x2);
        wr(TFE0 + 0x0308, 0);
        wr(TFE0 + 0x0100, 0);
        delay_ms(5);
        unsafe { STREAMING = false };
    }
    if was_front {
        gpio_set(GPIO_RESET1, false);
        delay_ms(3);
        gpio_set(GPIO_VIO, false);
        delay_ms(1);
        pmic_gpio1_set(false);
        delay_ms(1);
        gpio_set(GPIO_VANA1, false);
        let _ = branch(GCC_MCLK0 + 0x34, false);
        let _ = branch(GCC_TFE0 + 0x90, false);
        let _ = branch(GCC_PHYTIMER + 0x50, false);
    } else {
        gpio_set(GPIO_RESET, false);
        delay_ms(3);
        gpio_set(GPIO_VAF, false);
        gpio_set(GPIO_VANA, false);
        delay_ms(5);
        gpio_set(GPIO_VDIG, false);
        delay_ms(1);
        gpio_set(GPIO_VIO, false);
        let _ = branch(GCC_MCLK0 + 0x18, false);
        let _ = branch(GCC_TFE0 + 0x88, false);
        let _ = branch(GCC_PHYTIMER + 0x18, false);
    }
    // Cleanly power-cycle CAMSS GDSC so TFE0 + WM7 + CSID0 start from hardware reset on every flip.
    let _ = branch(GCC_TFE0 + 0xac, false);
    let _ = branch(GCC_TFE0 + 0x1c, false);
    let _ = branch(GCC_TFE0 + 0x7c, false);
    let _ = branch(GCC_CCI0 + 0x18, false);
    let _ = branch(GCC_TOP + 0x5c, false);
    let _ = branch(GCC_TOP + 0x54, false);
    let _ = branch(GCC_TOP + 0x44, false);
    let _ = branch(GCC_TOP + 0x28, false);
    gdsc_off();
    delay_ms(5);
}

pub fn invalidate(_offset: usize, _len: usize) {}

pub fn arm(offset: usize) {
    unsafe {
        ARMED_OFFSET = offset;
        LAST_FRAME_TICKS = ticks();
    }
    wr(TFE0 + 0x0048, 0xffff_ffff); // clear CSID RDI0 IRQ
    wr(TFE0 + 0x0080, 1);
    wr(TFE0 + 0x2304, DMA_IOVA);
    wr(TFE0 + 0x102c, 0x2); // reg_update RDI0
}

pub fn frame_done() -> bool {
    if unsafe { !STREAMING } {
        return false;
    }
    // Check CSID0 RDI0 INPUT_EOF IRQ (bit 9, 0x200)
    let st = rd(TFE0 + 0x0040);
    crate::process::shared::set(20, rd(TFE0 + 0x0020));
    crate::process::shared::set(21, rd(TFE0 + 0x0160));
    crate::process::shared::set(22, rd(TFE0 + 0x2368));
    if st & (1 << 9) == 0 {
        // Watchdog: if >150ms elapses without EOF (e.g. CSID0 overflow or missed IRQ),
        // clear status and re-arm RDI0 WM7 so the viewfinder can never freeze.
        let now = ticks();
        if now.wrapping_sub(unsafe { LAST_FRAME_TICKS }) > 150_000u64 * 20 {
            unsafe { LAST_FRAME_TICKS = now };
            wr(TFE0 + 0x0028, 0x0fff_ffff); // clear CSI2 RX IRQ
            wr(TFE0 + 0x0048, 0xffff_ffff); // clear CSID RDI0 IRQ
            wr(TFE0 + 0x0080, 1);
            wr(TFE0 + 0x0308, 1); // RESUME_AT_FRAME_BOUNDARY
            wr(TFE0 + 0x2304, DMA_IOVA);
            wr(TFE0 + 0x102c, 0x2); // reg_update RDI0
        }
        return false;
    }
    unsafe { LAST_FRAME_TICKS = ticks() };
    wr(TFE0 + 0x0048, st);
    wr(TFE0 + 0x0080, 1);

    // Front OV08F10 (3264x2448 MIPI RAW10 -> 816x612 RAW8) path:
    if unsafe { ACTIVE_FRONT } {
        const DMA_SECTION: usize = 1 << 21; // 2 MiB
        const FRONT_DMA_BYTES: usize = FRONT_RAW_STRIDE * FRONT_RAW_H; // 9.98 MiB (5 x 2 MiB caps: slots 8..12)
        unsafe {
            let mut rem = FRONT_DMA_BYTES;
            let mut slot = 8u32;
            while rem > 0 {
                let chunk = rem.min(DMA_SECTION);
                page_invalidate(slot, 0, chunk as u32);
                rem -= chunk;
                slot += 1;
            }
            let dst_base = (WINDOW + ARMED_OFFSET) as *mut u8;
            let src_base = DMA_VA as *const u8;
            let mut luma_sum: u64 = 0;
            let mut luma_cnt: u64 = 0;
            for dy in 0..(FRONT_OUT_H as usize) {
                // 4x4 same-color Bayer decimation (preserves exact 2x2 Bayer phase)
                let sy0 = (dy & !1) * 4 + (dy & 1);
                let srow0 = src_base.add(sy0 * FRONT_RAW_STRIDE);
                let srow2 = src_base.add((sy0 + 2) * FRONT_RAW_STRIDE);
                let drow = dst_base.add(dy * (FRONT_OUT_W as usize));
                let in_center_y = dy >= 120 && dy < 492 && (dy & 7) == 0;
                let mut dx = 0usize;
                let mut sx_grp = 0usize;
                while dx < FRONT_OUT_W as usize {
                    // 8 RAW10 pixels = 10 bytes: bytes 0..3 are px 0..3, bytes 5..8 are px 4..7.
                    // Average same-color pairs (0,2) and (1,3) across rows sy0 and sy0+2.
                    let p0 = (*srow0.add(sx_grp) as u16
                        + *srow0.add(sx_grp + 2) as u16
                        + *srow2.add(sx_grp) as u16
                        + *srow2.add(sx_grp + 2) as u16
                        + 2)
                        >> 2;
                    let p1 = (*srow0.add(sx_grp + 1) as u16
                        + *srow0.add(sx_grp + 3) as u16
                        + *srow2.add(sx_grp + 1) as u16
                        + *srow2.add(sx_grp + 3) as u16
                        + 2)
                        >> 2;
                    *drow.add(dx) = p0 as u8;
                    *drow.add(dx + 1) = p1 as u8;
                    if in_center_y && dx >= 160 && dx < 656 && (dx & 7) == 0 {
                        luma_sum += p1 as u64;
                        luma_cnt += 1;
                    }
                    dx += 2;
                    sx_grp += 10;
                }
            }
            FRAME_COUNT = FRAME_COUNT.wrapping_add(1);
            if FRAME_COUNT % 3 == 0 && luma_cnt > 0 {
                let avg_luma = (luma_sum / luma_cnt) as i32;
                let err = 96 - avg_luma;
                if err.abs() > 12 {
                    let next_ev = (AE_EV + (err / 3).clamp(-45, 45)).clamp(0, 1000);
                    if next_ev != AE_EV {
                        AE_EV = next_ev;
                        apply_front_ae(AE_EV);
                    }
                }
            }
        }
        return true;
    }

    // Invalidate CPU cache lines for the 2.8 MiB DMA buffer (caps 8 & 9 = 2 MiB each)
    // before reading TFE0's freshly written frame at full L1/L2 cached speed.
    const DMA_SECTION: usize = 1 << 21; // 2 MiB
    const DMA_BYTES: usize = RAW_STRIDE * RAW_H;
    unsafe {
        page_invalidate(8, 0, DMA_SECTION as u32);
        if DMA_BYTES > DMA_SECTION {
            page_invalidate(9, 0, (DMA_BYTES - DMA_SECTION) as u32);
        }
    }

    // 2x2 same-color box-averaged Bayer decimation: 2040x1148 MIPI RAW10 -> 1020x574 RAW8.
    // Averages all 4 same-color pixels in each 4x4 RGGB super-block (+6 dB SNR, zero aliasing)
    // while sampling center-weighted luma for live hardware AE.
    let dst_base = (WINDOW + unsafe { ARMED_OFFSET }) as *mut u8;
    let src_base = DMA_VA as *const u8;
    let mut luma_sum: u64 = 0;
    let mut luma_cnt: u64 = 0;
    unsafe {
        for dy in 0..(OUT_H as usize) {
            let sy0 = (dy & !1) * 2 + (dy & 1);
            let srow0 = src_base.add(sy0 * RAW_STRIDE);
            let srow2 = src_base.add((sy0 + 2) * RAW_STRIDE);
            let drow = dst_base.add(dy * (OUT_W as usize));
            let in_center_y = dy >= 120 && dy < 454 && (dy & 7) == 0;
            let mut dx = 0usize;
            let mut sx_grp = 0usize;
            while dx < OUT_W as usize {
                let p0 = (*srow0.add(sx_grp) as u16
                    + *srow0.add(sx_grp + 2) as u16
                    + *srow2.add(sx_grp) as u16
                    + *srow2.add(sx_grp + 2) as u16
                    + 2)
                    >> 2;
                let p1 = (*srow0.add(sx_grp + 1) as u16
                    + *srow0.add(sx_grp + 3) as u16
                    + *srow2.add(sx_grp + 1) as u16
                    + *srow2.add(sx_grp + 3) as u16
                    + 2)
                    >> 2;
                *drow.add(dx) = p0 as u8;
                *drow.add(dx + 1) = p1 as u8;
                if in_center_y && dx >= 200 && dx < 820 && (dx & 7) == 0 {
                    luma_sum += p1 as u64; // Gr/B sample in center ROI
                    luma_cnt += 1;
                }
                dx += 2;
                sx_grp += 5;
            }
        }

        FRAME_COUNT = FRAME_COUNT.wrapping_add(1);
        let avg_luma = if luma_cnt > 0 { (luma_sum / luma_cnt) as u32 } else { 100 };

        // Live Hardware Auto-Exposure every 3 frames (gives S5KJNS 2 frames to latch).
        if FRAME_COUNT % 3 == 0 {
            let target = 96i32;
            let err = target - avg_luma as i32;
            if err.abs() > 12 {
                let step = (err / 3).clamp(-45, 45);
                let next_ev = (AE_EV + step).clamp(0, 1000);
                if next_ev != AE_EV {
                    AE_EV = next_ev;
                    apply_hardware_ae(AE_EV);
                }
            }
        }

        // Live Continuous Contrast-Detect Autofocus (CDAF) on GT9764BA VCM.
        if VCM_OK {
            // Compute center 360x220 same-color gradient sharpness score (<0.15 ms on L1 cache).
            let mut score: u64 = 0;
            let mut y = 176usize;
            while y < 396 {
                let r0 = dst_base.add(y * (OUT_W as usize));
                let r2 = dst_base.add((y + 2) * (OUT_W as usize));
                let mut x = 330usize;
                while x < 690 {
                    let c = *r0.add(x) as i32;
                    let rx = *r0.add(x + 2) as i32;
                    let dyv = *r2.add(x) as i32;
                    score += ((c - rx).abs() + (c - dyv).abs()) as u64;
                    x += 4;
                }
                y += 4;
            }
            // Normalize sharpness by scene brightness so AE adjustments never bias CDAF.
            let score = (score << 8) / (avg_luma as u64).max(16);
            const COARSE_DACS: [u16; 9] = [120, 200, 280, 360, 440, 520, 600, 680, 760];
            if AF_WAIT_FRAMES > 0 {
                AF_WAIT_FRAMES -= 1;
            } else {
                match AF_STATE {
                    0 => {
                        // Coarse sweep
                        if score > AF_BEST_SCORE {
                            AF_BEST_SCORE = score;
                            AF_BEST_DAC = AF_CUR_DAC;
                        }
                        AF_STEP_IDX += 1;
                        if AF_STEP_IDX < COARSE_DACS.len() {
                            AF_CUR_DAC = COARSE_DACS[AF_STEP_IDX];
                            let _ = vcm_set_dac(AF_CUR_DAC);
                            AF_WAIT_FRAMES = 2;
                        } else {
                            // Transition to fine sweep around AF_BEST_DAC
                            AF_STATE = 1;
                            AF_FINE_BASE = (AF_BEST_DAC as i32 - 60).clamp(80, 820);
                            AF_STEP_IDX = 0;
                            AF_BEST_SCORE = 0;
                            AF_CUR_DAC = AF_FINE_BASE as u16;
                            let _ = vcm_set_dac(AF_CUR_DAC);
                            AF_WAIT_FRAMES = 2;
                        }
                    }
                    1 => {
                        // Fine sweep (7 steps x 20 DAC = +-60 around coarse peak)
                        if score > AF_BEST_SCORE {
                            AF_BEST_SCORE = score;
                            AF_BEST_DAC = AF_CUR_DAC;
                        }
                        AF_STEP_IDX += 1;
                        if AF_STEP_IDX < 7 {
                            AF_CUR_DAC = (AF_FINE_BASE + (AF_STEP_IDX as i32) * 20).clamp(60, 900) as u16;
                            let _ = vcm_set_dac(AF_CUR_DAC);
                            AF_WAIT_FRAMES = 2;
                        } else {
                            AF_CUR_DAC = AF_BEST_DAC;
                            let _ = vcm_set_dac(AF_CUR_DAC);
                            AF_LOCKED_SCORE = AF_BEST_SCORE.max(1);
                            AF_STATE = 2;
                            AF_DRIFT_COUNT = 0;
                        }
                    }
                    _ => {
                        // Locked: monitor for scene change (sharpness drop >30% or big luma shift)
                        let luma_delta = (avg_luma as i32 - AE_LAST_LUMA as i32).abs();
                        if score * 10 < AF_LOCKED_SCORE * 7 || luma_delta > 28 {
                            AF_DRIFT_COUNT = AF_DRIFT_COUNT.saturating_add(1);
                            if AF_DRIFT_COUNT >= 15 {
                                AF_STATE = 0;
                                AF_STEP_IDX = 0;
                                AF_BEST_SCORE = 0;
                                AF_CUR_DAC = COARSE_DACS[0];
                                let _ = vcm_set_dac(AF_CUR_DAC);
                                AF_WAIT_FRAMES = 2;
                                AF_DRIFT_COUNT = 0;
                            }
                        } else {
                            AF_DRIFT_COUNT = 0;
                        }
                    }
                }
            }
            AE_LAST_LUMA = avg_luma;
            crate::process::shared::set(
                23,
                ((VCM_OK as u32) << 31)
                    | ((AF_STATE as u32) << 28)
                    | (((AE_EV as u32) & 0x3ff) << 16)
                    | (AF_CUR_DAC as u32),
            );
        }
    }
    true
}

pub fn preview(_f: &Format, _offset: usize) {}
pub fn request() -> Option<u32> {
    None
}
pub fn developer(_request: u32) {}
pub fn note_state(_state: u32, _frames: u32) {}
