//! Touch backend for Moto G Play 2024 (fogona, Chipone ICNL9916C on QUPv3 SE0 SPI0).
//!
//! Exports `touch_initialize` and `touch_sample` called by `services/touch/events.c`.
//! The loader enables QUPv3 SE0 SPI0 clocks, muxes GPIO 0..3 / GPIO 80 / GPIO 86,
//! calibrates the GENI SPI MISO sampling edge, uploads the ICNL9916C SRAM firmware,
//! and boots the touch controller into Normal TCS mode.
//!
//! At runtime this isolated EL0 service owns only:
//!   - `0x0900_3000`: TLMM GPIO 80 (touch interrupt, active-low on bit 0 of `+0x04`)
//!   - `0x0900_8000`: QUPv3 SE0 SPI0 registers (4 pages)
//!   - `0x0900_6000`: RAM mailbox shared with Supervisor USB diagnostics
//!       `+0x00`: atomic USB input (valid bit 31, down bit 30, y and x in 15 bits each)
//!       `+0x40..+0x60`: live hardware touch telemetry (fwid, fwver, ok, err, irq_lo, x, y, down)

use core::arch::asm;
use core::sync::atomic::{AtomicU32, Ordering};

const GPIO80_VA: usize = 0x0900_3000;
const INJECT_VA: usize = 0x0900_6000;
const TELEM_VA: usize = INJECT_VA + 0x40;
const SPI_VA: usize = 0x0900_8000;

const X_MAX: u32 = 720;
const Y_MAX: u32 = 1600;

const TCS_RD_ADDR: u8 = 0xf1;
const CMD_INFO_CHIP_FW_ID_RO: u16 = 0x4003;
const CMD_INFO_FW_VER_RO: u16 = 0x4005;
const CMD_TP_DATA_COORDINATES_RO: u16 = 0x4103;
const CMD_TP_DATA_STATUS_RO: u16 = 0x4125;
const TOUCH_INFO_SIZE: usize = 112; // vkey(1) + num(1) + 10*msg(70) + debug(40)
const TCS_TAIL_SIZE: usize = 5;     // ecode(1) + cmd(2) + crc16(2)

static mut READY: bool = false;
static mut LAST_X: u32 = 0;
static mut LAST_Y: u32 = 0;
static mut LAST_DOWN: bool = false;
static mut POLL_COUNT: u32 = 0;
static mut OK_READS: u32 = 0;
static mut ERR_READS: u32 = 0;
static mut IRQ_LO_COUNT: u32 = 0;

#[inline(always)]
fn rd32(addr: usize) -> u32 {
    unsafe {
        let v = (addr as *const u32).read_volatile();
        asm!("dsb sy", options(nostack, preserves_flags));
        v
    }
}

#[inline(always)]
fn wr32(addr: usize, val: u32) {
    unsafe {
        asm!("dsb sy", options(nostack, preserves_flags));
        (addr as *mut u32).write_volatile(val);
        asm!("dsb sy", options(nostack, preserves_flags));
    }
}

#[inline(always)]
fn telem_set(slot: usize, val: u32) {
    unsafe {
        (TELEM_VA as *mut u32).add(slot).write_volatile(val);
    }
}

fn delay_us(us: u64) {
    let freq: u64;
    let start: u64;
    unsafe {
        asm!("mrs {}, cntfrq_el0", out(reg) freq, options(nomem, nostack));
        asm!("isb; mrs {}, cntvct_el0", out(reg) start, options(nomem, nostack));
    }
    let ticks = (freq.saturating_mul(us)) / 1_000_000;
    let target = start.wrapping_add(if ticks > 0 { ticks } else { 1 });
    loop {
        let now: u64;
        unsafe {
            asm!("mrs {}, cntvct_el0", out(reg) now, options(nomem, nostack));
        }
        if now.wrapping_sub(target) < (1u64 << 63) {
            break;
        }
    }
}

fn cts_crc16(data: &[u8]) -> u16 {
    let mut crc: u16 = 0;
    for &b in data {
        crc ^= (b as u16) << 8;
        for _ in 0..8 {
            if (crc & 0x8000) != 0 {
                crc = (crc << 1) ^ 0x8005;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

fn geni_spi_xfer(tx: &[u8], rx: &mut [u8]) -> bool {
    let txlen = tx.len();
    let rxlen = rx.len();
    wr32(SPI_VA + 0x250, 0); // SE_SPI_DEMUX_SEL = CS0
    wr32(SPI_VA + 0x618, 0xffff_ffff); // SE_GENI_M_IRQ_CLEAR

    let op: u32 = if txlen > 0 && rxlen > 0 {
        wr32(SPI_VA + 0x26c, txlen as u32);
        wr32(SPI_VA + 0x270, rxlen as u32);
        3 // SPI_TX_RX on Khaje GENI FW 0x102
    } else if txlen > 0 {
        wr32(SPI_VA + 0x26c, txlen as u32);
        1 // SPI_TX_ONLY
    } else if rxlen > 0 {
        wr32(SPI_VA + 0x270, rxlen as u32);
        2 // SPI_RX_ONLY
    } else {
        return true;
    };

    wr32(SPI_VA + 0x25c, 0); // SE_SPI_TRANS_CFG: CS_TOGGLE = 0
    wr32(SPI_VA + 0x600, op << 27); // SE_GENI_M_CMD0

    let mut ti = 0usize;
    let mut ri = 0usize;
    for _ in 0..100_000u32 {
        while ti < txlen {
            let cnt = rd32(SPI_VA + 0x800) & 0x0fff_ffff;
            if cnt >= 14 {
                break;
            }
            wr32(SPI_VA + 0x700, tx[ti] as u32);
            ti += 1;
        }
        while ri < rxlen {
            let cnt = rd32(SPI_VA + 0x804) & 0x01ff_ffff;
            if cnt == 0 {
                break;
            }
            rx[ri] = (rd32(SPI_VA + 0x780) & 0xff) as u8;
            ri += 1;
        }
        let irq = rd32(SPI_VA + 0x610);
        if (irq & 1) != 0 && ti == txlen {
            while ri < rxlen && (rd32(SPI_VA + 0x804) & 0x01ff_ffff) != 0 {
                rx[ri] = (rd32(SPI_VA + 0x780) & 0xff) as u8;
                ri += 1;
            }
            if ri == rxlen {
                wr32(SPI_VA + 0x618, irq);
                return true;
            }
        }
    }
    wr32(SPI_VA + 0x604, 1); // M_CMD_CANCEL
    delay_us(200);
    wr32(SPI_VA + 0x618, 0xffff_ffff);
    false
}

fn pack_tcs_read(cmd: u16, rdatalen: u16) -> [u8; 7] {
    let mut tx = [0u8; 7];
    tx[0] = TCS_RD_ADDR;
    tx[1] = (cmd & 0xff) as u8;
    tx[2] = (cmd >> 8) as u8;
    tx[3] = (rdatalen & 0xff) as u8;
    tx[4] = (rdatalen >> 8) as u8;
    let crc = cts_crc16(&tx[..5]);
    tx[5] = (crc & 0xff) as u8;
    tx[6] = (crc >> 8) as u8;
    tx
}

fn tcs_read_2cs(cmd: u16, out: &mut [u8]) -> bool {
    let rlen = out.len();
    if rlen + TCS_TAIL_SIZE > 128 {
        return false;
    }
    let tx = pack_tcs_read(cmd, rlen as u16);
    if !geni_spi_xfer(&tx, &mut []) {
        return false;
    }
    delay_us(120);
    let mut rx = [0u8; 128];
    let total = rlen + TCS_TAIL_SIZE;
    if !geni_spi_xfer(&[], &mut rx[..total]) {
        return false;
    }
    let crc_got = u16::from_le_bytes([rx[total - 2], rx[total - 1]]);
    let crc_exp = cts_crc16(&rx[..total - 2]);
    if crc_got != crc_exp || rx[total - 5] != 0 {
        return false;
    }
    out.copy_from_slice(&rx[..rlen]);
    true
}

fn tcs_read_touch_1cs(out: &mut [u8; TOUCH_INFO_SIZE]) -> bool {
    const TOTAL: usize = TOUCH_INFO_SIZE + TCS_TAIL_SIZE;
    let hdr = pack_tcs_read(CMD_TP_DATA_COORDINATES_RO, TOTAL as u16);
    let mut tx = [0u8; TOTAL];
    let mut rx = [0u8; TOTAL];
    tx[..7].copy_from_slice(&hdr);
    if !geni_spi_xfer(&tx, &mut rx) {
        return false;
    }
    let crc_got = u16::from_le_bytes([rx[TOTAL - 2], rx[TOTAL - 1]]);
    let crc_exp = cts_crc16(&rx[..TOTAL - 2]);
    if crc_got != crc_exp || rx[TOTAL - 5] != 0 {
        return false;
    }
    out.copy_from_slice(&rx[..TOUCH_INFO_SIZE]);
    true
}

fn read_touch_packet(irq_low: bool) -> bool {
    let mut info = [0u8; TOUCH_INFO_SIZE];
    let ok = if irq_low {
        tcs_read_touch_1cs(&mut info) || tcs_read_2cs(CMD_TP_DATA_STATUS_RO, &mut info)
    } else {
        tcs_read_2cs(CMD_TP_DATA_STATUS_RO, &mut info)
    };
    if !ok {
        unsafe {
            ERR_READS = ERR_READS.wrapping_add(1);
            telem_set(3, ERR_READS);
        }
        return false;
    }
    unsafe {
        OK_READS = OK_READS.wrapping_add(1);
        telem_set(2, OK_READS);
    }

    let num = (info[1] as usize).min(10);
    let mut found_down = false;
    let mut fx = unsafe { LAST_X };
    let mut fy = unsafe { LAST_Y };
    for i in 0..num {
        let base = 2 + i * 7;
        let x = u16::from_le_bytes([info[base + 1], info[base + 2]]) as u32;
        let y = u16::from_le_bytes([info[base + 3], info[base + 4]]) as u32;
        let ev = info[base + 6];
        // CTS_DEVICE_TOUCH_EVENT: 1=DOWN, 2=MOVE, 3=STAY, 4=UP
        if ev == 1 || ev == 2 || ev == 3 {
            fx = x.min(X_MAX - 1);
            fy = y.min(Y_MAX - 1);
            found_down = true;
            break;
        }
    }
    unsafe {
        LAST_X = fx;
        LAST_Y = fy;
        LAST_DOWN = found_down;
        telem_set(5, fx);
        telem_set(6, fy);
        telem_set(7, if found_down { 1 } else { 0 });
    }
    true
}

#[no_mangle]
pub extern "C" fn touch_initialize(error: *mut u8) {
    unsafe {
        if !error.is_null() {
            *error = 0;
        }
    }
    let fwrev = rd32(SPI_VA + 0x068);
    if ((fwrev >> 8) & 0xff) != 1 {
        telem_set(0, 0xdead_0001);
        return;
    }
    let mut idb = [0u8; 2];
    let mut verb = [0u8; 2];
    let id_ok = tcs_read_2cs(CMD_INFO_CHIP_FW_ID_RO, &mut idb);
    let ver_ok = tcs_read_2cs(CMD_INFO_FW_VER_RO, &mut verb);
    let fwid = u16::from_le_bytes(idb) as u32;
    let fwver = u16::from_le_bytes(verb) as u32;
    telem_set(0, if id_ok { fwid } else { 0xeeee_0000 | fwid });
    telem_set(1, if ver_ok { fwver } else { 0xeeee_0000 | fwver });
    if id_ok && fwid != 0 && fwid != 0xffff {
        unsafe {
            READY = true;
        }
    }
}

#[no_mangle]
pub extern "C" fn touch_sample(x: *mut u32, y: *mut u32, down: *mut bool) -> bool {
    // A held USB contact persists between polls. Deliver its release once,
    // then resume sampling the panel. A concurrent new press stays pending.
    let mailbox = unsafe { &*(INJECT_VA as *const AtomicU32) };
    let sample = mailbox.load(Ordering::Acquire);
    if sample & (1 << 31) != 0 {
        let held = sample & (1 << 30) != 0;
        if !held {
            let _ = mailbox.compare_exchange(sample, 0, Ordering::AcqRel, Ordering::Acquire);
        }
        unsafe {
            *x = sample & 0x7fff;
            *y = (sample >> 15) & 0x7fff;
            *down = held;
        }
        return true;
    }

    // 2. Poll real Chipone ICNL9916C hardware when initialized.
    if unsafe { READY } {
        let irq_low = (rd32(GPIO80_VA + 0x04) & 1) == 0;
        let poll = unsafe {
            POLL_COUNT = POLL_COUNT.wrapping_add(1);
            if irq_low {
                IRQ_LO_COUNT = IRQ_LO_COUNT.wrapping_add(1);
                telem_set(4, IRQ_LO_COUNT);
            }
            POLL_COUNT
        };
        if irq_low || unsafe { LAST_DOWN } || (poll & 3) == 0 {
            read_touch_packet(irq_low);
        }
        unsafe {
            *x = LAST_X;
            *y = LAST_Y;
            *down = LAST_DOWN;
        }
        return true;
    }

    unsafe {
        *x = 0;
        *y = 0;
        *down = false;
    }
    true
}
