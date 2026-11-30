//! PM6125 PON, read through the AP's SPMI v5 observer channel.
use crate::process::policy::{Board, DvfsStep, Opp, Reading, Snapshot, Zone};
use crate::protocol::*;

const PON: usize = 0x0900_0700;
const SUBTYPE: u8 = 0x05;
const RT_STS: u8 = 0x10;

fn observer_read(channel: usize, register: u8) -> Option<u8> {
    unsafe {
        let base = channel as *mut u32;
        base.write_volatile((1 << 27) | (u32::from(register) << 4)); // EXT_READL, one byte
        core::arch::asm!("dsb sy", options(nostack, preserves_flags));
        for _ in 0..2048 {
            let status = base.add(2).read_volatile();
            if status & 0xf != 0 {
                return (status & 0xf == 1).then(|| base.add(6).read_volatile() as u8);
            }
        }
        None
    }
}

fn pon_read(register: u8) -> Option<u8> { observer_read(PON, register) }

// PMIC arbiter v5 EXT_WRITEL, EE0's dedicated PON write channel.
fn pon_write(register: u8, byte: u8) -> bool {
    unsafe {
        let base = 0x0900_1000 as *mut u32;
        base.add(4).write_volatile(u32::from(byte));
        core::arch::asm!("dsb sy", options(nostack, preserves_flags));
        base.write_volatile(u32::from(register) << 4);
        core::arch::asm!("dsb sy", options(nostack, preserves_flags));
        for _ in 0..2048 {
            let status = base.add(2).read_volatile() & 15;
            if status != 0 {
                return status == 1 && pon_read(register) == Some(byte);
            }
        }
    }
    false
}

#[path = "restart.rs"]
mod restart;

pub fn prepare_bootloader() -> Message {
    if restart::prepare(pon_read, pon_write) { Message::result(1) } else { Message::error(OFFLINE) }
}

pub fn key() -> Message {
    let keys = pon_read(RT_STS);
    #[cfg(daily_audio)]
    {
        // PM6125 GPIO5 is active low (PPID 0xc4, APID 0x98).
        // RESIN is volume-down on PON Gen2, bit 1 of RT_STS.
        let up = observer_read(0x0900_0c00, RT_STS);
        let sample = match (up, keys) {
            (Some(gpio), Some(pon)) => 4 | u32::from(gpio & 1 == 0) | u32::from(pon & 2),
            _ => 0,
        };
        unsafe { (0x0901_5004 as *mut u32).write_volatile(sample) };
    }
    match (pon_read(SUBTYPE), keys) {
        (Some(4), Some(keys)) => Message::result(u32::from(keys & 1)),
        _ => Message::error(OFFLINE),
    }
}

pub fn command(value: u32) -> Message {
    match value {
        0 | 1 => Message::result(value), // The Open Runtime handles scanout and the lock screen.
        2 => {
            extern "C" {
                fn fogona_power_off();
            }
            restart::shutdown(pon_read, pon_write, || {
                let frequency: u64;
                let start: u64;
                unsafe {
                    core::arch::asm!("mrs {}, cntfrq_el0", out(reg) frequency);
                    core::arch::asm!("mrs {}, cntvct_el0", out(reg) start);
                }
                loop {
                    let now: u64;
                    unsafe { core::arch::asm!("mrs {}, cntvct_el0", out(reg) now) };
                    if now.wrapping_sub(start) >= frequency.div_ceil(10_000) { break; }
                }
            }, || unsafe { fogona_power_off() });
            Message::error(OFFLINE) // A successful power-off never returns.
        }
        _ => Message::error(INVALID),
    }
}

#[path = "gauge.rs"]
mod gauge;

pub fn battery_percent() -> i32 {
    gauge::sample().map_or(-1, |(soc, _)| i32::from(soc))
}
pub fn read() -> Message {
    gauge::sample().map_or_else(|| Message::error(OFFLINE), |(soc, mv)| Message::result(soc.into()).with_arg(mv.into()))
}
pub fn radio_rails(_: bool) -> Message {
    Message::error(OFFLINE)
}

pub const ZONE: Zone = Zone {
    warm: 60_000,
    hot: 75_000,
    critical: 95_000,
    hysteresis: 5_000,
};
pub struct Hardware;
// No programmable operating points on this board yet. Keep the boot clocks.
impl Hardware {
    pub fn start() -> Self { Self }
    pub fn start_point(&self) -> usize { 0 }
}
impl Board for Hardware {
    fn temperature(&mut self) -> Reading {
        Reading::Absent
    }
    fn load_percent(&mut self) -> Option<u32> {
        None
    }
    fn opps(&self) -> &'static [Opp] {
        &[]
    }
    fn apply(&mut self, _: DvfsStep) -> bool {
        false
    }
    fn power(&mut self, value: u32) -> bool {
        command(value).op == OK
    }
    fn screen_peripherals(&mut self, _: bool) {}
    fn publish(&mut self, _: &Snapshot) {}
}

#[cfg(daily_audio)]
pub fn speakers(enable: bool) -> Message {
    if gauge::speakers(enable) { Message::result(1) } else { Message::error(OFFLINE) }
}
