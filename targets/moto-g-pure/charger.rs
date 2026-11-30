//! The external bq25601 charger (I2C5, address 0x6b; the stock kernel's
//! CONFIG_MTK_BQ2560x_SUPPORT). LK hands over with charging switched off
//! (REG01 CHG_CONFIG 0) for the kernel's charger driver to switch on; with
//! nothing switching it on, the battery only ever discharges, slowly on the
//! cable (the power path carries the phone until the port falls short) and
//! then it runs flat however long it stays plugged in. Power keeps it on.
//!
//! Only the registers below are touched; the input limit, charge current,
//! I2C watchdog and safety timer stay as LK left them (on this phone: 2.0 A
//! in, 1.98 A charge, watchdog and timer off). What this adds:
//! - charging on (CHG_CONFIG) and the input not in high impedance (EN_HIZ),
//! - the charge voltage at most 4.336 V (the step under the stock tree's
//!   battery_cv 4.35 V; LK leaves 4.4 V),
//! - charging off outside the stock tree's 0-50 °C, back on below 47 °C and
//!   from 6 °C (max_charge_temp / min_charge_temp and their hysteresis).

/// The charger's registers, behind the bus (power.rs drives I2C5; the host
/// test a model).
pub trait Regs {
    fn read(&mut self, reg: u8) -> Option<u8>;
    fn write(&mut self, reg: u8, value: u8) -> bool;
}

pub const ADDRESS: u8 = 0x6b;
const REG00: u8 = 0x00;
const REG01: u8 = 0x01;
const REG04: u8 = 0x04;
const REG0B: u8 = 0x0b;
const EN_HIZ: u8 = 1 << 7;
const CHG_CONFIG: u8 = 1 << 4;
/// REG0B bits 6-3: 0010 is the bq25601.
const PN_BQ25601: u8 = 0b0010;
/// VREG (REG04 bits 7-3): 3.856 V + 32 mV a step; 15 is 4.336 V.
pub const VREG_MAX: u8 = 15;

const HOT_STOP_MC: i32 = 50_000;
const HOT_RESUME_MC: i32 = 47_000;
const COLD_STOP_MC: i32 = 0;
const COLD_RESUME_MC: i32 = 6_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    /// Not looked at yet.
    Unknown = 0,
    /// No bq25601 answered; nothing is written.
    Absent = 1,
    /// Charging on.
    Charging = 2,
    /// Charging off: the battery is too hot or too cold.
    TempHold = 3,
}

pub struct Charger {
    pub state: State,
    /// Register writes made (each a fix of what was found).
    pub writes: u32,
    /// Reads or writes the bus refused.
    pub failures: u32,
    /// REG01 and REG04 after the last pass, for `power hw 18`.
    pub reg01: u8,
    pub reg04: u8,
}

impl Charger {
    pub const fn new() -> Self {
        Charger { state: State::Unknown, writes: 0, failures: 0, reg01: 0, reg04: 0 }
    }

    /// One pass: find the chip once, then hold its settings to the rule
    /// above for battery temperature `temp_mc` (None: no reading, which
    /// keeps the current decision).
    pub fn maintain(&mut self, regs: &mut impl Regs, temp_mc: Option<i32>) {
        if self.state == State::Absent {
            return;
        }
        if self.state == State::Unknown {
            match regs.read(REG0B) {
                Some(v) if (v >> 3) & 0xf == PN_BQ25601 => self.state = State::Charging,
                _ => {
                    self.state = State::Absent;
                    return;
                }
            }
        }
        if let Some(t) = temp_mc {
            self.state = match self.state {
                State::Charging if t >= HOT_STOP_MC || t < COLD_STOP_MC => State::TempHold,
                State::TempHold if t < HOT_RESUME_MC && t >= COLD_RESUME_MC => State::Charging,
                s => s,
            };
        }
        let charge = self.state == State::Charging;
        self.hold(regs, REG00, |v| v & !EN_HIZ);
        self.hold(regs, REG04, |v| if v >> 3 > VREG_MAX { (VREG_MAX << 3) | (v & 7) } else { v });
        self.hold(regs, REG01, |v| if charge { v | CHG_CONFIG } else { v & !CHG_CONFIG });
        self.reg01 = regs.read(REG01).unwrap_or(0);
        self.reg04 = regs.read(REG04).unwrap_or(0);
    }

    /// Read `reg` and write `want(value)` back if it differs.
    fn hold(&mut self, regs: &mut impl Regs, reg: u8, want: impl Fn(u8) -> u8) {
        let Some(v) = regs.read(reg) else {
            self.failures += 1;
            return;
        };
        let w = want(v);
        if w != v {
            if regs.write(reg, w) {
                self.writes += 1;
            } else {
                self.failures += 1;
            }
        }
    }
}
