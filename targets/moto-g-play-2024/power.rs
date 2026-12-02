//! PM6125 PON (SPMI v5), SE2 fuel gauges (CW2217B / RT9426A / SM5602) & speaker amps,
//! and SE1 battery chargers (SGM41542 / BQ25890 / SC89890H).
use crate::process::charger::{self, Charger, FOGONA_CANDIDATES};
use crate::process::policy::{AccelSample, Board, DvfsStep, Opp, Reading, Snapshot, Zone};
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

struct Se1Bus {
    configured: bool,
    last_irq: u32,
}

impl Se1Bus {
    fn new() -> Self {
        Self { configured: false, last_irq: 0 }
    }
    fn ready(&mut self) -> bool {
        if !self.configured {
            // SE1 vote mask: M/S AHB + CORE + CORE_2X + S1 (bit 11) = 0x0bc0.
            self.configured = gauge::CHARGER_BUS.configure_with(0x0bc0);
        }
        self.configured
    }
    fn publish_diag(&self) {
        let base = gauge::TELEMETRY_BASE as *mut u32;
        let branch = gauge::CHARGER_BUS.raw_branch();
        let proto = if branch & (1 << 31) == 0 {
            gauge::CHARGER_BUS.raw_reg(0x68)
        } else {
            0xdead_0001
        };
        let ios = if branch & (1 << 31) == 0 {
            (gauge::CHARGER_BUS.raw_reg(0x908) & 0xffff)
                | ((gauge::CHARGER_BUS.raw_reg(0x40) & 0xffff) << 16)
        } else {
            0
        };
        let gpio = gauge::CHARGER_BUS.raw_gpio();
        unsafe {
            base.add(8).write_volatile(branch);
            base.add(9).write_volatile(proto);
            base.add(10).write_volatile(ios);
            base.add(11).write_volatile(gpio);
            base.add(12).write_volatile(self.last_irq);
        }
    }
}

impl charger::Bus for Se1Bus {
    fn read(&mut self, addr: u8, reg: u8) -> Option<u8> {
        if !self.ready() {
            return None;
        }
        let (v, irq) = gauge::CHARGER_BUS.byte_with_irq(addr, reg);
        self.last_irq = irq;
        if v.is_none() {
            self.configured = false;
        }
        v
    }
    fn write(&mut self, addr: u8, reg: u8, value: u8) -> Option<()> {
        if !self.ready() {
            return None;
        }
        if gauge::CHARGER_BUS.write_byte(addr, reg, value) {
            Some(())
        } else {
            self.configured = false;
            None
        }
    }
}

pub fn battery_percent() -> i32 {
    gauge::sample().map_or(-1, |r| i32::from(r.soc))
}
pub fn read() -> Message {
    gauge::sample().map_or_else(|| Message::error(OFFLINE), |r| Message::result(r.soc.into()).with_arg(r.mv.into()))
}
pub fn radio_rails(_: bool) -> Message {
    Message::error(OFFLINE)
}

/// Battery thermal protection thresholds (milli-degrees C): warm 42 °C, hot 47 °C, critical 60 °C.
pub const ZONE: Zone = Zone {
    warm: 42_000,
    hot: 47_000,
    critical: 60_000,
    hysteresis: 3_000,
};
pub struct Hardware {
    pub charger: Charger,
    se1: Se1Bus,
}

#[cfg(daily_audio)]
const ACCEL_MAGIC: u32 = 0x4343_4156;
#[cfg(daily_audio)]
const ACCEL_PAGE: usize = 0x0901_a000;

// No programmable operating points on this board yet. Keep the boot clocks.
impl Hardware {
    pub fn start() -> Self {
        Self {
            charger: Charger::new(),
            se1: Se1Bus::new(),
        }
    }
    pub fn start_point(&self) -> usize { 0 }
}

impl Board for Hardware {
    fn temperature(&mut self) -> Reading {
        match gauge::sample() {
            Some(r) => match r.temp_mc {
                Some(mc) => Reading::Ok(mc),
                None => Reading::Failed,
            },
            None => Reading::Absent,
        }
    }
    fn charge(&mut self, battery_mc: Option<i32>, now: u64) -> [u32; 2] {
        // Bootstrap writes 1 to telemetry word 16 on USB SET_CONFIGURATION, 0 on disconnect/reset.
        let usb_host = unsafe { (gauge::TELEMETRY_BASE as *const u32).add(16).read_volatile() != 0 };
        self.charger.usb_host(usb_host);
        let report = self.charger.tick(&mut self.se1, &FOGONA_CANDIDATES, battery_mc, now);
        self.se1.publish_diag();
        let words = report.words();
        unsafe {
            let base = gauge::TELEMETRY_BASE as *mut u32;
            base.add(5).write_volatile(words[0]);
            base.add(6).write_volatile(words[1]);
            base.add(7).write_volatile(self.charger.raw_id());
            base.add(13).write_volatile(self.charger.raw_typec_id());
            base.add(14).write_volatile(self.charger.typec_ma());
        }
        words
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
    fn accel_sample(&mut self) -> Option<AccelSample> {
        #[cfg(daily_audio)]
        {
            let base = ACCEL_PAGE as *const u32;
            let magic = unsafe { base.read_volatile() };
            if magic != ACCEL_MAGIC {
                return None;
            }
            // Radio (core 3 under SMP) writes x/y/z/chip_id, fences, then increments seq.
            // Retry briefly if a sample update races with our read on core 0.
            for _ in 0..4 {
                let seq1 = unsafe { base.add(3).read_volatile() };
                unsafe { core::arch::asm!("dmb ishld", options(nostack, preserves_flags)) };
                let state = unsafe { base.add(1).read_volatile() };
                let chip_id = unsafe { base.add(2).read_volatile() };
                let x = unsafe { base.add(4).read_volatile() } as i32;
                let y = unsafe { base.add(5).read_volatile() } as i32;
                let z = unsafe { base.add(6).read_volatile() } as i32;
                unsafe { core::arch::asm!("dmb ishld", options(nostack, preserves_flags)) };
                let seq2 = unsafe { base.add(3).read_volatile() };
                if seq1 == seq2 {
                    return Some(AccelSample {
                        state,
                        chip: (chip_id >> 8) as u8,
                        id: chip_id as u8,
                        seq: seq1,
                        x_um_s2: x,
                        y_um_s2: y,
                        z_um_s2: z,
                    });
                }
            }
            return None;
        }
        #[cfg(not(daily_audio))]
        None
    }
}

#[cfg(daily_audio)]
pub fn speakers(enable: bool) -> Message {
    if gauge::speakers(enable) { Message::result(1) } else { Message::error(OFFLINE) }
}
